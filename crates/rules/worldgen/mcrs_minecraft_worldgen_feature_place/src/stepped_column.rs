use glam::IVec3;
use mcrs_minecraft_random::Random;
use mcrs_minecraft_value_provider::IntProvider;
use mcrs_minecraft_worldgen_feature::placer::{Predicate, Site, StateMask, WorldGenVolume};

use mcrs_minecraft_worldgen_tree_place::provider::StateProvider;
use mcrs_voxel::BlockPos;

#[derive(Clone, Debug)]
pub struct CompiledSteppedColumnCluster {
    pub block: StateProvider,
    pub continue_through: Predicate,
    pub can_replace: Predicate,
    pub cannot_place_on: StateMask,
    pub cluster_reach: IntProvider,
    pub column_count: IntProvider,
    pub column_reach: IntProvider,
    pub height: IntProvider,
}

pub fn place_stepped_column_cluster<W>(
    config: &CompiledSteppedColumnCluster,
    site: &mut Site<'_, W>,
    origin: BlockPos,
) -> bool
where
    W: WorldGenVolume,
{
    if !can_place_at(config, site, origin) {
        return false;
    }
    let column_height = config.height.sample(site.rng);
    let cluster_reach = column_height.min(config.cluster_reach.sample(site.rng));
    let count = config.column_count.sample(site.rng);
    let span = 2 * cluster_reach + 1;

    let mut placed = false;
    for _ in 0..count {
        let x = origin.x - cluster_reach + site.rng.next_i32_bound(span);
        let y = origin.y + site.rng.next_i32_bound(1);
        let z = origin.z - cluster_reach + site.rng.next_i32_bound(span);
        let center = BlockPos::new(x, y, z);
        let height = column_height - (center.as_ivec3() - origin.as_ivec3()).abs().element_sum();
        if height >= 0 {
            let reach = config.column_reach.sample(site.rng);
            placed |= place_column(config, site, center, height, reach);
        }
    }
    placed
}

fn place_column<W>(
    config: &CompiledSteppedColumnCluster,
    site: &mut Site<'_, W>,
    center: BlockPos,
    column_height: i32,
    reach: i32,
) -> bool
where
    W: WorldGenVolume,
{
    let mut placed_any = false;
    for dz in -reach..=reach {
        for dx in -reach..=reach {
            let at = center + IVec3::new(dx, 0, dz);
            let step_limit = (at.as_ivec3() - center.as_ivec3()).abs().element_sum();
            let start = if config.can_replace.test(site, at) {
                find_surface(config, site, at, step_limit)
            } else {
                find_air(config, site, at, step_limit)
            };
            let Some(mut cursor) = start else {
                continue;
            };
            let mut remaining = column_height - step_limit / 2;
            while remaining >= 0 {
                if config.can_replace.test(site, cursor) {
                    let state = config.block.state(site, cursor);
                    site.set(cursor, state);
                    placed_any = true;
                } else if !config.continue_through.test(site, cursor) {
                    break;
                }
                cursor += IVec3::Y;
                remaining -= 1;
            }
        }
    }
    placed_any
}

fn find_surface<W: WorldGenVolume>(
    config: &CompiledSteppedColumnCluster,
    site: &mut Site<'_, W>,
    from: BlockPos,
    mut limit: i32,
) -> Option<BlockPos> {
    let floor = site.volume.extent().min_y + 1;
    let mut cursor = from;
    while cursor.y > floor && limit > 0 {
        limit -= 1;
        if can_place_at(config, site, cursor) {
            return Some(cursor);
        }
        cursor -= IVec3::Y;
    }
    None
}

fn find_air<W: WorldGenVolume>(
    config: &CompiledSteppedColumnCluster,
    site: &mut Site<'_, W>,
    from: BlockPos,
    mut limit: i32,
) -> Option<BlockPos> {
    let extent = site.volume.extent();
    let ceiling = extent.min_y + extent.depth - 1;
    let mut cursor = from;
    while cursor.y <= ceiling && limit > 0 {
        limit -= 1;
        if site.holds(&config.cannot_place_on, cursor) {
            return None;
        }
        if site.is_air(cursor) {
            return Some(cursor);
        }
        cursor += IVec3::Y;
    }
    None
}

fn can_place_at<W: WorldGenVolume>(
    config: &CompiledSteppedColumnCluster,
    site: &mut Site<'_, W>,
    pos: BlockPos,
) -> bool {
    if !config.can_replace.test(site, pos) {
        return false;
    }
    let below = pos - IVec3::Y;
    !site.is_air(below) && !site.holds(&config.cannot_place_on, below)
}

#[cfg(test)]
mod tests {
    use mcrs_minecraft_worldgen_feature::placer::{DeniedAccesses, mask_of};

    use mcrs_minecraft_chunk::VoxelId;
    use mcrs_minecraft_random::worldgen::WorldgenRandom;

    use super::*;
    use mcrs_minecraft_worldgen_fixtures::{AIR, FakeVolume};

    const BASALT: VoxelId = VoxelId(4);
    const STONE: VoxelId = VoxelId(5);
    const BLACKSTONE: VoxelId = VoxelId(6);
    const AT: BlockPos = BlockPos::new(0, 50, 0);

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

    fn config(
        cluster_reach: IntProvider,
        column_count: IntProvider,
        column_reach: IntProvider,
        height: IntProvider,
    ) -> CompiledSteppedColumnCluster {
        CompiledSteppedColumnCluster {
            block: StateProvider::Simple(BASALT),
            continue_through: Predicate::MatchingStates {
                offset: IVec3::ZERO,
                states: mask_of([BASALT]),
            },
            can_replace: Predicate::MatchingStates {
                offset: IVec3::ZERO,
                states: mask_of([AIR]),
            },
            cannot_place_on: mask_of([BLACKSTONE]),
            cluster_reach,
            column_count,
            column_reach,
            height,
        }
    }

    fn floor() -> FakeVolume {
        let cells = (-8..=8).flat_map(|x| (-8..=8).map(move |z| ((x, AT.y - 1, z), STONE)));
        FakeVolume::with(cells)
    }

    #[test]
    fn a_cluster_over_air_refuses_before_it_draws() {
        let config = config(
            IntProvider::Constant(2),
            IntProvider::Constant(3),
            IntProvider::Constant(1),
            IntProvider::Constant(5),
        );
        let mut volume = FakeVolume::default();
        let mut rng = WorldgenRandom::new(6);
        let before = rng.clone();

        assert!(!with_site(&mut volume, &mut rng, |site| {
            place_stepped_column_cluster(&config, site, AT)
        }));
        assert_eq!(rng, before);
        assert!(volume.writes.is_empty());
    }

    #[test]
    fn every_column_draws_three_positions_and_a_reach() {
        let config = config(
            IntProvider::Constant(2),
            IntProvider::Constant(4),
            IntProvider::uniform(2, 3),
            IntProvider::Constant(5),
        );
        let mut volume = floor();
        let mut rng = WorldgenRandom::new(19);

        assert!(with_site(&mut volume, &mut rng, |site| {
            place_stepped_column_cluster(&config, site, AT)
        }));

        let mut replay = WorldgenRandom::new(19);
        for _ in 0..4 {
            let x = AT.x - 2 + replay.next_i32_bound(5);
            let y = AT.y + replay.next_i32_bound(1);
            let z = AT.z - 2 + replay.next_i32_bound(5);
            if 5 - (IVec3::new(x, y, z) - AT.as_ivec3()).abs().element_sum() >= 0 {
                replay.next_i32_bound(2);
            }
        }
        assert_eq!(rng, replay, "a simple provider draws nothing per block");
    }

    #[test]
    fn a_column_of_no_reach_writes_nothing() {
        let config = config(
            IntProvider::Constant(2),
            IntProvider::Constant(4),
            IntProvider::Constant(0),
            IntProvider::Constant(5),
        );
        let mut volume = floor();
        let mut rng = WorldgenRandom::new(19);

        assert!(!with_site(&mut volume, &mut rng, |site| {
            place_stepped_column_cluster(&config, site, AT)
        }));
        assert!(volume.writes.is_empty());
    }

    #[test]
    fn a_column_steps_down_as_it_leaves_its_own_centre() {
        let config = config(
            IntProvider::Constant(0),
            IntProvider::Constant(1),
            IntProvider::Constant(1),
            IntProvider::Constant(3),
        );
        let mut volume = floor();
        let mut rng = WorldgenRandom::new(19);

        assert!(with_site(&mut volume, &mut rng, |site| {
            place_stepped_column_cluster(&config, site, AT)
        }));

        let mut heights: std::collections::HashMap<(i32, i32), i32> =
            std::collections::HashMap::new();
        for ((x, _, z), state) in &volume.writes {
            assert_eq!(*state, BASALT);
            *heights.entry((*x, *z)).or_default() += 1;
        }
        let mut columns: Vec<((i32, i32), i32)> = heights.into_iter().collect();
        columns.sort_unstable();
        assert_eq!(
            columns,
            vec![
                ((-1, -1), 3),
                ((-1, 0), 4),
                ((-1, 1), 3),
                ((0, -1), 4),
                ((0, 1), 4),
                ((1, -1), 3),
                ((1, 0), 4),
                ((1, 1), 3),
            ]
        );
    }
}
