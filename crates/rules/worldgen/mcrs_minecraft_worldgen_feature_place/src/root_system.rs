use glam::IVec3;
use mcrs_minecraft_core::HeightmapName;
use mcrs_minecraft_random::Random;
use mcrs_minecraft_worldgen_feature::placer::{Predicate, Site, StateMask, WorldGenVolume};
use mcrs_voxel::BlockPos;

use mcrs_minecraft_worldgen_tree_place::provider::StateProvider;
use mcrs_minecraft_worldgen_tree_place::survive::SurviveRule;

const BY_2D: [IVec3; 4] = [
    IVec3::new(0, 0, 1),
    IVec3::new(-1, 0, 0),
    IVec3::new(0, 0, -1),
    IVec3::new(1, 0, 0),
];

#[derive(Clone, Debug)]
pub struct CompiledRootSystem {
    pub required_vertical_space_for_tree: i32,
    pub level_test_distance: i32,
    pub max_level_deviation: i32,
    pub root_radius: i32,
    pub root_replaceable: StateMask,
    pub root_state_provider: StateProvider,
    pub root_placement_attempts: i32,
    pub root_column_max_height: i32,
    pub hanging_root_radius: i32,
    pub hanging_roots_vertical_span: i32,
    pub hanging_root_state_provider: StateProvider,
    pub hanging_root_placement_attempts: i32,
    pub allowed_vertical_water_for_tree: i32,
    pub allowed_tree_position: Predicate,
    pub hanging_survive: Option<SurviveRule>,
}

pub fn place_root_system<W>(
    config: &CompiledRootSystem,
    site: &mut Site<'_, W>,
    origin: BlockPos,
    place_tree: impl FnMut(&mut Site<'_, W>, BlockPos) -> bool,
) -> bool
where
    W: WorldGenVolume,
{
    if !site.is_air(origin) {
        return false;
    }
    if place_dirt_and_tree(config, site, origin, place_tree) {
        place_hanging_roots(config, site, origin);
    }
    true
}

fn place_dirt_and_tree<W>(
    config: &CompiledRootSystem,
    site: &mut Site<'_, W>,
    origin: BlockPos,
    mut place_tree: impl FnMut(&mut Site<'_, W>, BlockPos) -> bool,
) -> bool
where
    W: WorldGenVolume,
{
    let mut working = origin;
    for step in 0..config.root_column_max_height {
        working.y += 1;
        if site.height(HeightmapName::WorldSurface, working.x, working.z) < working.y {
            return false;
        }
        if !config.allowed_tree_position.test(site, working)
            || !space_for_tree(config, site, working)
        {
            continue;
        }
        let below = working - IVec3::Y;
        if site.holds(&site.states.lava_fluid, below) || !site.holds(&site.states.solid, below) {
            return false;
        }
        if place_tree(site, working) {
            place_dirt(config, site, origin, origin.y + step);
            return true;
        }
    }
    false
}

fn space_for_tree<W: WorldGenVolume>(
    config: &CompiledRootSystem,
    site: &mut Site<'_, W>,
    pos: BlockPos,
) -> bool {
    let mut up = pos;
    for above_origin in 1..=config.required_vertical_space_for_tree {
        up.y += 1;
        let air = site.is_air(up);
        let shallow_water = above_origin < config.allowed_vertical_water_for_tree
            && site.holds(&site.states.water_fluid, up);
        if !air && !shallow_water {
            return false;
        }
    }

    if config.level_test_distance > 0 {
        for offset in BY_2D {
            let corner = pos + offset * config.level_test_distance;
            let deviation = IVec3::Y * config.max_level_deviation;
            if site.is_air(corner - deviation) || !site.is_air(corner + deviation) {
                return false;
            }
        }
    }
    true
}

fn place_dirt<W: WorldGenVolume>(
    config: &CompiledRootSystem,
    site: &mut Site<'_, W>,
    origin: BlockPos,
    target_height: i32,
) {
    for y in origin.y..target_height {
        for _ in 0..config.root_placement_attempts {
            let x = origin.x + site.rng.next_i32_bound(config.root_radius)
                - site.rng.next_i32_bound(config.root_radius);
            let z = origin.z + site.rng.next_i32_bound(config.root_radius)
                - site.rng.next_i32_bound(config.root_radius);
            let at = BlockPos::new(x, y, z);
            if site.holds(&config.root_replaceable, at) {
                let state = config.root_state_provider.state(site, at);
                site.set(at, state);
            }
        }
    }
}

fn place_hanging_roots<W: WorldGenVolume>(
    config: &CompiledRootSystem,
    site: &mut Site<'_, W>,
    origin: BlockPos,
) {
    for _ in 0..config.hanging_root_placement_attempts {
        let x = site.rng.next_i32_bound(config.hanging_root_radius)
            - site.rng.next_i32_bound(config.hanging_root_radius);
        let y = site.rng.next_i32_bound(config.hanging_roots_vertical_span)
            - site.rng.next_i32_bound(config.hanging_roots_vertical_span);
        let z = site.rng.next_i32_bound(config.hanging_root_radius)
            - site.rng.next_i32_bound(config.hanging_root_radius);
        let at = origin + IVec3::new(x, y, z);
        if !site.is_air(at) {
            continue;
        }
        let state = config.hanging_root_state_provider.state(site, at);
        let survives = config
            .hanging_survive
            .as_ref()
            .is_none_or(|rule| rule.test(state, at, |q| site.get(q)));
        if survives && site.holds(&site.states.solid, at + IVec3::Y) {
            site.set(at, state);
        }
    }
}

#[cfg(test)]
mod tests {
    use mcrs_minecraft_worldgen_feature::placer::{DeniedAccesses, mask_of};

    use mcrs_minecraft_chunk::VoxelId;
    use mcrs_minecraft_random::worldgen::WorldgenRandom;

    use super::*;
    use mcrs_minecraft_worldgen_fixtures::{AIR, FakeVolume};

    const DIRT: VoxelId = VoxelId(1);
    const ROOTED: VoxelId = VoxelId(2);
    const HANGING: VoxelId = VoxelId(3);

    const ORIGIN: BlockPos = BlockPos::new(0, 30, 0);
    const SURFACE: i32 = 63;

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

    fn fixture() -> (CompiledRootSystem, FakeVolume) {
        let config = CompiledRootSystem {
            required_vertical_space_for_tree: 3,
            level_test_distance: 0,
            max_level_deviation: 0,
            root_radius: 3,
            root_replaceable: mask_of([DIRT]),
            root_state_provider: StateProvider::Simple(ROOTED),
            root_placement_attempts: 2,
            root_column_max_height: 100,
            hanging_root_radius: 2,
            hanging_roots_vertical_span: 2,
            hanging_root_state_provider: StateProvider::Simple(HANGING),
            hanging_root_placement_attempts: 2,
            allowed_vertical_water_for_tree: 1,
            allowed_tree_position: Predicate::MatchingStates {
                offset: IVec3::ZERO,
                states: mask_of([AIR]),
            },
            hanging_survive: None,
        };

        let mut volume = FakeVolume::default();
        volume.world.solid = mask_of([DIRT]);
        for x in -8..=8 {
            for z in -8..=8 {
                for y in 0..=SURFACE {
                    volume.blocks.insert((x, y, z), DIRT);
                }
                volume.heights.insert((x, z), 200);
            }
        }
        volume.blocks.insert((ORIGIN.x, ORIGIN.y, ORIGIN.z), AIR);
        (config, volume)
    }

    #[test]
    fn a_root_system_plants_its_tree_and_fills_the_column_under_it() {
        let (config, mut volume) = fixture();
        let mut rng = WorldgenRandom::new(4242);
        let mut planted = None;
        assert!(with_site(&mut volume, &mut rng, |site| place_root_system(
            &config,
            site,
            ORIGIN,
            |_, at| {
                planted = Some(at);
                true
            }
        )));
        assert_eq!(
            planted,
            Some(BlockPos::new(0, SURFACE + 1, 0)),
            "the first air cell over solid ground"
        );

        let rows = SURFACE - ORIGIN.y;
        let mut replay = WorldgenRandom::new(4242);
        for _ in 0..rows * config.root_placement_attempts {
            for _ in 0..4 {
                replay.next_i32_bound(config.root_radius);
            }
        }
        for _ in 0..config.hanging_root_placement_attempts {
            replay.next_i32_bound(config.hanging_root_radius);
            replay.next_i32_bound(config.hanging_root_radius);
            replay.next_i32_bound(config.hanging_roots_vertical_span);
            replay.next_i32_bound(config.hanging_roots_vertical_span);
            replay.next_i32_bound(config.hanging_root_radius);
            replay.next_i32_bound(config.hanging_root_radius);
        }
        assert_eq!(
            rng, replay,
            "four draws per dirt attempt over {rows} rows, then six per hanging attempt"
        );

        let rooted = volume
            .writes
            .iter()
            .filter(|(_, state)| *state == ROOTED)
            .count();
        assert!(rooted > 0, "the column under the tree is rooted");
        assert!(
            volume
                .writes
                .iter()
                .all(|((_, y, _), state)| *state != ROOTED || (ORIGIN.y..SURFACE).contains(y)),
            "rooted dirt stays between the origin and the tree: {:?}",
            volume.writes
        );
    }

    #[test]
    fn an_origin_that_is_not_air_places_nothing() {
        let (config, mut volume) = fixture();
        volume.blocks.insert((ORIGIN.x, ORIGIN.y, ORIGIN.z), DIRT);
        let mut rng = WorldgenRandom::new(4242);
        let before = rng.clone();
        assert!(!with_site(&mut volume, &mut rng, |site| place_root_system(
            &config,
            site,
            ORIGIN,
            |_, _| panic!("no tree is planted")
        )));
        assert!(volume.writes.is_empty());
        assert_eq!(rng, before, "and it draws nothing");
    }

    #[test]
    fn a_refused_tree_leaves_the_column_untouched() {
        let (config, mut volume) = fixture();
        let mut rng = WorldgenRandom::new(4242);
        let mut attempts = 0;
        assert!(with_site(&mut volume, &mut rng, |site| place_root_system(
            &config,
            site,
            ORIGIN,
            |_, _| {
                attempts += 1;
                false
            }
        )));
        assert!(attempts > 0, "the nested feature was offered a position");
        assert!(volume.writes.is_empty(), "{:?}", volume.writes);
    }
}
