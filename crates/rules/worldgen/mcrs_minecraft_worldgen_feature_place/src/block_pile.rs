use glam::IVec3;
use mcrs_minecraft_random::Random;
use mcrs_minecraft_worldgen_feature::placer::{Site, StateMask, WorldGenVolume};
use mcrs_voxel::BlockPos;

use mcrs_minecraft_worldgen_tree_place::provider::StateProvider;

#[derive(Clone, Debug)]
pub struct CompiledBlockPile {
    pub state_provider: StateProvider,
    pub dirt_path: StateMask,
}

const MIN_HEIGHT_ABOVE_BOTTOM: i32 = 5;

pub fn place_block_pile<W: WorldGenVolume>(
    cfg: &CompiledBlockPile,
    site: &mut Site<'_, W>,
    at: BlockPos,
) -> bool {
    if at.y < site.volume.extent().min_y + MIN_HEIGHT_ABOVE_BOTTOM {
        return false;
    }

    let x_radius = 2 + site.rng.next_i32_bound(2);
    let z_radius = 2 + site.rng.next_i32_bound(2);

    for z in at.z - z_radius..=at.z + z_radius {
        for y in at.y..=at.y + 1 {
            for x in at.x - x_radius..=at.x + x_radius {
                let dx = at.x - x;
                let dz = at.z - z;
                let inside = (dx * dx + dz * dz) as f32
                    <= site.rng.next_f32() * 10.0 - site.rng.next_f32() * 6.0;
                if inside || site.rng.next_f32() < 0.031 {
                    try_place(cfg, site, BlockPos::new(x, y, z));
                }
            }
        }
    }
    true
}

fn try_place<W: WorldGenVolume>(cfg: &CompiledBlockPile, site: &mut Site<'_, W>, pos: BlockPos) {
    if !site.is_air(pos) {
        return;
    }
    let below = site.get(pos - IVec3::Y);
    let may_place = if cfg.dirt_path.contains(below.0 as usize) {
        site.rng.next_bool()
    } else {
        site.states.sturdy_up.contains(below.0 as usize)
    };
    if !may_place {
        return;
    }
    let state = cfg.state_provider.state(site, pos);
    site.set(pos, state);
}

#[cfg(test)]
mod tests {
    use mcrs_minecraft_worldgen_feature::placer::{DeniedAccesses, mask_of};

    use mcrs_minecraft_random::worldgen::WorldgenRandom;

    use super::*;
    use mcrs_minecraft_chunk::VoxelId;
    use mcrs_minecraft_worldgen_fixtures::FakeVolume;

    const SNOW: VoxelId = VoxelId(2);
    const DIRT: VoxelId = VoxelId(3);
    const PATH: VoxelId = VoxelId(4);
    const AT: BlockPos = BlockPos::new(0, 64, 0);

    fn with_site<T>(
        volume: &mut FakeVolume,
        rng: &mut WorldgenRandom,
        run: impl FnOnce(&mut Site<'_, FakeVolume>) -> T,
    ) -> T {
        let states = volume.world.clone();
        let mut denied = DeniedAccesses::default();
        run(&mut Site {
            volume,
            states: &states,
            denied: &mut denied,
            rng,
        })
    }

    fn config() -> CompiledBlockPile {
        CompiledBlockPile {
            state_provider: StateProvider::Simple(SNOW),
            dirt_path: mask_of([PATH]),
        }
    }

    fn ground(state: VoxelId) -> FakeVolume {
        let mut volume = FakeVolume::default();
        volume.world.sturdy_up = mask_of([DIRT, PATH]);
        for x in -8..=8 {
            for z in -8..=8 {
                volume.blocks.insert((x, AT.y - 1, z), state);
            }
        }
        volume
    }

    #[test]
    fn every_cell_of_the_box_spends_its_floats_in_the_references_order() {
        let cfg = config();
        let mut volume = ground(DIRT);
        let mut rng = WorldgenRandom::new(4242);

        assert!(with_site(&mut volume, &mut rng, |site| place_block_pile(
            &cfg, site, AT
        )));

        let mut replay = WorldgenRandom::new(4242);
        let x_radius = 2 + replay.next_i32_bound(2);
        let z_radius = 2 + replay.next_i32_bound(2);
        let mut expected = Vec::new();
        for z in AT.z - z_radius..=AT.z + z_radius {
            for y in AT.y..=AT.y + 1 {
                for x in AT.x - x_radius..=AT.x + x_radius {
                    let dx = AT.x - x;
                    let dz = AT.z - z;
                    let inside = (dx * dx + dz * dz) as f32
                        <= replay.next_f32() * 10.0 - replay.next_f32() * 6.0;
                    if (inside || replay.next_f32() < 0.031) && y == AT.y {
                        expected.push((x, y, z));
                    }
                }
            }
        }
        assert_eq!(rng, replay, "two radii and two or three floats per cell");

        let written: Vec<(i32, i32, i32)> = volume.writes.iter().map(|(pos, _)| *pos).collect();
        assert_eq!(written, expected);
        assert!(volume.writes.iter().all(|(_, state)| *state == SNOW));
    }

    #[test]
    fn a_path_below_spends_a_draw_the_shape_test_would_not() {
        let cfg = config();
        let mut plain = ground(DIRT);
        let mut paths = ground(PATH);
        let mut plain_rng = WorldgenRandom::new(11);
        let mut path_rng = WorldgenRandom::new(11);

        with_site(&mut plain, &mut plain_rng, |site| {
            place_block_pile(&cfg, site, AT)
        });
        with_site(&mut paths, &mut path_rng, |site| {
            place_block_pile(&cfg, site, AT)
        });

        assert_ne!(plain_rng, path_rng, "the coin per candidate cell");
    }

    #[test]
    fn a_pile_too_close_to_the_bottom_of_the_world_draws_nothing() {
        let cfg = config();
        let mut volume = ground(DIRT);
        let mut rng = WorldgenRandom::new(1);
        let before = rng.clone();

        assert!(!with_site(&mut volume, &mut rng, |site| place_block_pile(
            &cfg,
            site,
            BlockPos::new(0, -60, 0)
        )));
        assert_eq!(rng, before);
        assert!(volume.writes.is_empty());
    }
}
