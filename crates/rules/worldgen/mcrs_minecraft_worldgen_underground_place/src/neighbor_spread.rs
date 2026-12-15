use glam::IVec3;
use mcrs_minecraft_core::Direction;
use mcrs_minecraft_value_provider::IntProvider;
use mcrs_minecraft_worldgen_feature::placer::{Predicate, Site, StateMask, WorldGenVolume};
use mcrs_voxel::BlockPos;

use mcrs_minecraft_worldgen_tree_place::provider::StateProvider;

#[derive(Clone, Debug)]
pub struct CompiledNeighborSpread {
    pub block: StateProvider,
    pub accepted_neighbors: StateMask,
    pub can_replace: Predicate,
    pub attempts: IntProvider,
    pub xz_offset: IntProvider,
    pub y_offset: IntProvider,
}

pub fn place_random_neighbor_spread<W: WorldGenVolume>(
    cfg: &CompiledNeighborSpread,
    site: &mut Site<'_, W>,
    at: BlockPos,
) -> bool {
    let state = cfg.block.state(site, at);
    site.set(at, state);

    let attempts = cfg.attempts.sample(site.rng);
    for _ in 0..attempts {
        let x = cfg.xz_offset.sample(site.rng);
        let y = cfg.y_offset.sample(site.rng);
        let z = cfg.xz_offset.sample(site.rng);
        let pos = at + IVec3::new(x, y, z);
        if !cfg.can_replace.test(site, pos) {
            continue;
        }

        let mut neighbours = 0;
        for direction in Direction::ALL {
            let neighbour = pos + direction.normal();
            if site.holds(&cfg.accepted_neighbors, neighbour) {
                neighbours += 1;
            }
            if neighbours > 1 {
                break;
            }
        }

        if neighbours == 1 {
            let state = cfg.block.state(site, pos);
            site.set(pos, state);
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use mcrs_minecraft_random::Random;
    use mcrs_minecraft_worldgen_feature::placer::{DeniedAccesses, mask_of};

    use mcrs_minecraft_chunk::VoxelId;
    use mcrs_minecraft_random::worldgen::WorldgenRandom;
    use mcrs_minecraft_value_provider::DispatchedIntProvider;

    use super::*;
    use mcrs_minecraft_worldgen_feature::placer::BoxRegion;
    use mcrs_minecraft_worldgen_fixtures::AIR;

    const GLOWSTONE: VoxelId = VoxelId(1);
    const AT: BlockPos = BlockPos::new(0, 80, 0);

    fn config(attempts: i32) -> CompiledNeighborSpread {
        CompiledNeighborSpread {
            block: StateProvider::Simple(GLOWSTONE),
            accepted_neighbors: mask_of([GLOWSTONE]),
            can_replace: Predicate::MatchingStates {
                offset: IVec3::ZERO,
                states: mask_of([AIR]),
            },
            attempts: IntProvider::Constant(attempts),
            xz_offset: IntProvider::Dispatched(DispatchedIntProvider::Uniform {
                min_inclusive: -2,
                max_inclusive: 2,
            }),
            y_offset: IntProvider::Dispatched(DispatchedIntProvider::Uniform {
                min_inclusive: -2,
                max_inclusive: 0,
            }),
        }
    }

    fn place(
        cfg: &CompiledNeighborSpread,
        volume: &mut BoxRegion,
        rng: &mut WorldgenRandom,
    ) -> bool {
        let world = volume.world.clone();
        let mut denied = DeniedAccesses::default();
        let mut site = Site {
            volume,
            states: &world,
            denied: &mut denied,
            rng,
        };
        place_random_neighbor_spread(cfg, &mut site, AT)
    }

    #[test]
    fn every_attempt_draws_its_three_offsets_in_order() {
        let cfg = config(12);
        let mut volume = BoxRegion::arena();
        let mut rng = WorldgenRandom::new(2024);

        assert!(place(&cfg, &mut volume, &mut rng));

        let mut replay = WorldgenRandom::new(2024);
        for _ in 0..12 {
            replay.next_int_between_inclusive(-2, 2);
            replay.next_int_between_inclusive(-2, 0);
            replay.next_int_between_inclusive(-2, 2);
        }
        assert_eq!(rng, replay, "three offsets an attempt, and nothing else");

        assert_eq!(volume.written()[0], ((AT.x, AT.y, AT.z), GLOWSTONE));
        assert!(
            volume.written().len() > 1,
            "the seed block should have grown neighbours: {:?}",
            volume.written()
        );
    }

    #[test]
    fn a_candidate_with_two_neighbours_is_refused() {
        let mut cfg = config(1);
        cfg.xz_offset = IntProvider::Constant(0);
        cfg.y_offset = IntProvider::Constant(1);
        let mut volume = BoxRegion::arena_with([((AT.x, AT.y + 2, AT.z), GLOWSTONE)]);
        let mut rng = WorldgenRandom::new(7);

        place(&cfg, &mut volume, &mut rng);

        assert_eq!(
            volume.written(),
            vec![((AT.x, AT.y, AT.z), GLOWSTONE)],
            "the candidate above the origin sits between two glowstones"
        );
    }
}
