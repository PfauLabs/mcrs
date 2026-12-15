use mcrs_minecraft_chunk::VoxelId;
use mcrs_minecraft_core::Direction;
use mcrs_minecraft_worldgen_feature::placer::{Site, WorldGenVolume};
use mcrs_voxel::BlockPos;

pub fn place_vines<W: WorldGenVolume>(
    vine: &[VoxelId; 6],
    site: &mut Site<'_, W>,
    at: BlockPos,
) -> bool {
    if !site.is_air(at) {
        return false;
    }
    for (direction, &state) in Direction::ALL.into_iter().zip(vine) {
        if direction == Direction::Down {
            continue;
        }
        let neighbour = site.get(at + direction.normal());
        if site.states.sturdy_up.contains(neighbour.0 as usize) {
            site.set(at, state);
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {

    use mcrs_minecraft_random::worldgen::WorldgenRandom;
    use mcrs_minecraft_worldgen_feature::placer::{DeniedAccesses, single_state};

    use super::*;
    use mcrs_minecraft_worldgen_feature::placer::BoxRegion;

    const STONE: VoxelId = VoxelId(1);
    const AT: BlockPos = BlockPos::new(0, 70, 0);

    fn cave(mut volume: BoxRegion) -> BoxRegion {
        volume.world.sturdy_up = single_state(STONE);
        volume
    }

    fn config() -> [VoxelId; 6] {
        [
            VoxelId(20),
            VoxelId(21),
            VoxelId(22),
            VoxelId(23),
            VoxelId(24),
            VoxelId(25),
        ]
    }

    #[test]
    fn the_walls_are_tried_north_south_west_east() {
        let cfg = config();
        let mut volume = cave(BoxRegion::arena_with([
            ((AT.x, AT.y, AT.z + 1), STONE),
            ((AT.x, AT.y, AT.z - 1), STONE),
        ]));

        let world = volume.world.clone();
        let mut denied = DeniedAccesses::default();
        let mut rng = WorldgenRandom::new(0);
        let mut site = Site {
            volume: &mut volume,
            states: &world,
            denied: &mut denied,
            rng: &mut rng,
        };
        assert!(place_vines(&cfg, &mut site, AT));
        assert_eq!(volume.written(), vec![((AT.x, AT.y, AT.z), cfg[2])]);
    }
}
