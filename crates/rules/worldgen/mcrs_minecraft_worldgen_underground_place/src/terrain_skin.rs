use mcrs_minecraft_block::StateMask;
use std::sync::Arc;

use glam::IVec3;
use mcrs_minecraft_biome::biome_climate::{BiomeClimate, RAIN_TEMPERATURE, temperature};
use mcrs_minecraft_chunk::VoxelId;
use mcrs_minecraft_core::Direction;
use mcrs_minecraft_core::HeightmapName;
use mcrs_minecraft_random::Random;
use mcrs_minecraft_value_provider::IntProvider;
use mcrs_minecraft_worldgen_feature::placer::{Predicate, Site, WorldGenVolume};
use mcrs_voxel::BlockPos;

use mcrs_minecraft_worldgen_feature::column::scan_column;
use mcrs_minecraft_worldgen_tree_place::provider::StateProvider;
use mcrs_minecraft_worldgen_tree_place::tables::BlockTables;

#[derive(Clone, Debug)]
pub struct CompiledDisk {
    pub state_provider: StateProvider,
    pub target: Predicate,
    pub radius: IntProvider,
    pub half_height: i32,
}

pub fn place_disk<W: WorldGenVolume>(
    cfg: &CompiledDisk,
    site: &mut Site<'_, W>,
    at: BlockPos,
) -> bool {
    let top = at.y + cfg.half_height;
    let bottom = at.y - cfg.half_height - 1;
    let radius = cfg.radius.sample(site.rng);

    let mut placed = false;
    for dz in -radius..=radius {
        for dx in -radius..=radius {
            if dx * dx + dz * dz > radius * radius {
                continue;
            }
            for y in (bottom + 1..=top).rev() {
                let pos = BlockPos::new(at.x + dx, y, at.z + dz);
                if !cfg.target.test(site, pos) {
                    continue;
                }
                if let Some(state) = cfg.state_provider.optional_state(site, pos) {
                    site.set(pos, state);
                    placed = true;
                }
            }
        }
    }
    placed
}

#[derive(Clone, Debug)]
pub struct CompiledBlueIce {
    pub blue_ice: VoxelId,
    pub packed_ice: VoxelId,
    pub ice: VoxelId,
}

pub fn place_blue_ice<W: WorldGenVolume>(
    cfg: &CompiledBlueIce,
    site: &mut Site<'_, W>,
    at: BlockPos,
) -> bool {
    if at.y > site.volume.extent().sea_level - 1 {
        return false;
    }
    if !site.holds(&site.states.water_states, at)
        && !site.holds(&site.states.water_states, at - IVec3::Y)
    {
        return false;
    }
    let beside_packed_ice = Direction::ALL[1..]
        .iter()
        .any(|direction| site.get(at + direction.normal()) == cfg.packed_ice);
    if !beside_packed_ice {
        return false;
    }

    site.set(at, cfg.blue_ice);
    for _ in 0..200 {
        let y_offset = site.rng.next_i32_bound(5) - site.rng.next_i32_bound(6);
        let mut reach = 3;
        if y_offset < 2 {
            reach += y_offset / 2;
        }
        if reach < 1 {
            continue;
        }
        let pos = at
            + IVec3::new(
                site.rng.next_i32_bound(reach) - site.rng.next_i32_bound(reach),
                y_offset,
                site.rng.next_i32_bound(reach) - site.rng.next_i32_bound(reach),
            );
        let state = site.get(pos);
        if !site.is_air(pos)
            && !site.holds(&site.states.water_states, pos)
            && state != cfg.packed_ice
            && state != cfg.ice
        {
            continue;
        }
        for direction in Direction::ALL {
            let neighbour = pos + direction.normal();
            if site.get(neighbour) == cfg.blue_ice {
                site.set(pos, cfg.blue_ice);
                break;
            }
        }
    }
    true
}

#[derive(Clone, Debug)]
pub struct CompiledUnderwaterMagma {
    pub floor_search_range: i32,
    pub placement_radius_around_floor: i32,
    pub placement_probability_per_valid_position: f32,
    pub magma: VoxelId,
}

pub fn place_underwater_magma<W: WorldGenVolume>(
    cfg: &CompiledUnderwaterMagma,
    site: &mut Site<'_, W>,
    at: BlockPos,
) -> bool {
    let Some(floor) = water_floor(cfg, site, at) else {
        return false;
    };
    let radius = cfg.placement_radius_around_floor;
    let mut placed = false;
    for z in -radius..=radius {
        for y in -radius..=radius {
            for x in -radius..=radius {
                if site.rng.next_f32() >= cfg.placement_probability_per_valid_position {
                    continue;
                }
                let pos = BlockPos::new(at.x + x, floor + y, at.z + z);
                if is_valid_placement(site, pos) {
                    site.set(pos, cfg.magma);
                    placed = true;
                }
            }
        }
    }
    placed
}

fn water_floor<W: WorldGenVolume>(
    cfg: &CompiledUnderwaterMagma,
    site: &mut Site<'_, W>,
    at: BlockPos,
) -> Option<i32> {
    let water = &site.states.water_states;
    scan_column(
        site,
        at,
        cfg.floor_search_range,
        |s| water.contains(s.0 as usize),
        |s| !water.contains(s.0 as usize),
    )
    .and_then(|column| column.floor)
}

fn is_valid_placement<W: WorldGenVolume>(site: &mut Site<'_, W>, pos: BlockPos) -> bool {
    if site.holds(&site.states.water_states, pos) || site.is_air(pos) {
        return false;
    }
    if !site.holds(&site.states.solid_render, pos - IVec3::Y) {
        return false;
    }
    Direction::HORIZONTAL
        .iter()
        .all(|side| site.holds(&site.states.solid_render, pos + side.normal()))
}

#[derive(Clone, Debug)]
pub struct CompiledFreezeTopLayer {
    pub biomes: Vec<BiomeClimate>,
    pub ice: VoxelId,
    pub snow: VoxelId,
    pub snow_layers_8: VoxelId,
    pub snow_states: StateMask,
    pub cannot_support_snow: StateMask,
    pub support_override_snow: StateMask,
    pub tables: Arc<BlockTables>,
}

pub fn place_freeze_top_layer<W: WorldGenVolume>(
    cfg: &CompiledFreezeTopLayer,
    site: &mut Site<'_, W>,
    at: BlockPos,
) -> bool {
    let sea_level = site.volume.extent().sea_level;
    for dx in 0..16 {
        for dz in 0..16 {
            let x = at.x + dx;
            let z = at.z + dz;
            let y = site.height(HeightmapName::MotionBlocking, x, z);
            let top = BlockPos::new(x, y, z);
            let below = top - IVec3::Y;
            let Some(climate) = cfg.biomes.get(usize::from(site.biome(top))) else {
                continue;
            };

            if should_freeze(climate, site, below, sea_level) {
                site.set(below, cfg.ice);
            }
            if should_snow(cfg, climate, site, top, sea_level) {
                site.set(top, cfg.snow);
                let under = site.get(below);
                if let Some(snowy) = cfg.tables.snowy.get(&under) {
                    site.set(below, *snowy);
                }
            }
        }
    }
    true
}

fn should_freeze<W: WorldGenVolume>(
    climate: &BiomeClimate,
    site: &mut Site<'_, W>,
    pos: BlockPos,
    sea_level: i32,
) -> bool {
    if warm_enough_to_rain(climate, pos, sea_level) || !site.volume.extent().contains(pos.y) {
        return false;
    }
    site.holds(&site.states.freezable_water, pos)
}

fn should_snow<W: WorldGenVolume>(
    cfg: &CompiledFreezeTopLayer,
    climate: &BiomeClimate,
    site: &mut Site<'_, W>,
    pos: BlockPos,
    sea_level: i32,
) -> bool {
    if !climate.has_precipitation || warm_enough_to_rain(climate, pos, sea_level) {
        return false;
    }
    if !site.volume.extent().contains(pos.y) {
        return false;
    }
    if !site.is_air(pos) && !site.holds(&cfg.snow_states, pos) {
        return false;
    }
    snow_survives(cfg, site, pos - IVec3::Y)
}

fn snow_survives<W: WorldGenVolume>(
    cfg: &CompiledFreezeTopLayer,
    site: &mut Site<'_, W>,
    below: BlockPos,
) -> bool {
    if site.holds(&cfg.cannot_support_snow, below) {
        return false;
    }
    if site.holds(&cfg.support_override_snow, below) {
        return true;
    }
    site.holds(&site.states.sturdy_up, below) || site.get(below) == cfg.snow_layers_8
}

fn warm_enough_to_rain(climate: &BiomeClimate, pos: BlockPos, sea_level: i32) -> bool {
    temperature(climate, pos, sea_level) >= RAIN_TEMPERATURE
}

#[cfg(test)]
mod tests {
    use mcrs_minecraft_worldgen_feature::placer::{DeniedAccesses, mask_of};

    use mcrs_minecraft_random::worldgen::WorldgenRandom;
    use mcrs_minecraft_value_provider::{DispatchedIntProvider, IntProvider};

    use super::*;
    use mcrs_minecraft_worldgen_feature::placer::BoxRegion;

    const DIRT: VoxelId = VoxelId(1);
    const CLAY: VoxelId = VoxelId(2);
    const WATER: VoxelId = VoxelId(3);
    const PACKED_ICE: VoxelId = VoxelId(4);
    const BLUE_ICE: VoxelId = VoxelId(5);
    const ICE: VoxelId = VoxelId(6);
    const STONE: VoxelId = VoxelId(7);
    const MAGMA: VoxelId = VoxelId(8);
    const SNOW: VoxelId = VoxelId(9);
    const GRASS: VoxelId = VoxelId(10);
    const SNOWY_GRASS: VoxelId = VoxelId(11);
    const FLOWING_WATER: VoxelId = VoxelId(12);
    const FALLING_WATER: VoxelId = VoxelId(13);

    fn seeded() -> WorldgenRandom {
        WorldgenRandom::new(0x5ca1e)
    }

    fn on_site<T>(
        volume: &mut BoxRegion,
        rng: &mut WorldgenRandom,
        place: impl FnOnce(&mut Site<'_, BoxRegion>) -> T,
    ) -> T {
        let world = volume.world.clone();
        let mut denied = DeniedAccesses::default();
        let mut site = Site {
            volume,
            states: &world,
            denied: &mut denied,
            rng,
        };
        place(&mut site)
    }

    fn shore(mut volume: BoxRegion) -> BoxRegion {
        volume.world.water_states = mask_of([WATER, FLOWING_WATER, FALLING_WATER]);
        volume.world.freezable_water = mask_of([WATER]);
        volume.world.solid_render = mask_of([STONE, DIRT]);
        volume.world.sturdy_up = mask_of([GRASS, STONE, DIRT]);
        volume
    }

    fn filled(state: VoxelId, top: i32) -> BoxRegion {
        let mut volume = shore(BoxRegion::arena());
        for x in -12..=12 {
            for z in -12..=12 {
                for y in -8..=top {
                    volume.seed(BlockPos::new(x, y, z), state);
                }
            }
        }
        volume
    }

    #[test]
    fn a_disk_draws_one_radius_and_fills_a_flat_circle() {
        let cfg = CompiledDisk {
            state_provider: StateProvider::Simple(CLAY),
            target: Predicate::MatchingStates {
                offset: IVec3::ZERO,
                states: mask_of([DIRT]),
            },
            radius: IntProvider::Dispatched(DispatchedIntProvider::Uniform {
                min_inclusive: 2,
                max_inclusive: 3,
            }),
            half_height: 1,
        };
        let mut volume = filled(DIRT, 40);
        let mut rng = seeded();
        assert!(on_site(&mut volume, &mut rng, |site| place_disk(
            &cfg,
            site,
            BlockPos::new(0, 30, 0)
        )));

        let mut replay = seeded();
        let radius = cfg.radius.sample(&mut replay);
        assert_eq!(rng, replay, "a simple provider draws nothing per column");

        let expected: Vec<(i32, i32, i32)> = (-radius..=radius)
            .flat_map(|dz| (-radius..=radius).map(move |dx| (dx, dz)))
            .filter(|(dx, dz)| dx * dx + dz * dz <= radius * radius)
            .flat_map(|(dx, dz)| [(dx, 31, dz), (dx, 30, dz), (dx, 29, dz)])
            .collect();
        let mut written: Vec<(i32, i32, i32)> = volume
            .writes
            .iter()
            .map(|(pos, _)| (pos.x, pos.y, pos.z))
            .collect();
        let mut wanted = expected.clone();
        written.sort_unstable();
        wanted.sort_unstable();
        assert_eq!(
            written, wanted,
            "half_height 1 reaches one above the origin and two below"
        );
        assert!(volume.writes.iter().all(|(_, state)| *state == CLAY));
    }

    #[test]
    fn a_disk_over_the_wrong_block_still_draws_its_radius() {
        let radius = IntProvider::Dispatched(DispatchedIntProvider::Uniform {
            min_inclusive: 2,
            max_inclusive: 3,
        });
        let cfg = CompiledDisk {
            state_provider: StateProvider::Simple(CLAY),
            target: Predicate::MatchingStates {
                offset: IVec3::ZERO,
                states: mask_of([WATER]),
            },
            radius: radius.clone(),
            half_height: 1,
        };
        let mut volume = filled(DIRT, 40);
        let mut rng = seeded();
        assert!(!on_site(&mut volume, &mut rng, |site| place_disk(
            &cfg,
            site,
            BlockPos::new(0, 30, 0)
        )));
        assert!(volume.writes.is_empty());

        let mut replay = seeded();
        radius.sample(&mut replay);
        assert_eq!(rng, replay, "the radius is spent before the first read");
    }

    fn blue_ice_config() -> CompiledBlueIce {
        CompiledBlueIce {
            blue_ice: BLUE_ICE,
            packed_ice: PACKED_ICE,
            ice: ICE,
        }
    }

    #[test]
    fn blue_ice_spends_six_draws_on_each_of_its_two_hundred_attempts() {
        let cfg = blue_ice_config();
        let mut volume = filled(WATER, 40);
        volume.seed(BlockPos::new(0, 31, 0), PACKED_ICE);
        let mut rng = seeded();
        assert!(on_site(&mut volume, &mut rng, |site| place_blue_ice(
            &cfg,
            site,
            BlockPos::new(0, 30, 0)
        )));

        let mut replay = seeded();
        for _ in 0..200 {
            let y_offset = replay.next_i32_bound(5) - replay.next_i32_bound(6);
            let reach = if y_offset < 2 { 3 + y_offset / 2 } else { 3 };
            assert!(reach >= 1, "the reach never falls below one");
            replay.next_i32_bound(reach);
            replay.next_i32_bound(reach);
            replay.next_i32_bound(reach);
            replay.next_i32_bound(reach);
        }
        assert_eq!(rng, replay);

        assert_eq!(
            volume.writes.first().map(|(pos, _)| *pos),
            Some(BlockPos::new(0, 30, 0)),
            "the seed goes down before the attempts start"
        );
        assert!(volume.writes.iter().all(|(_, state)| *state == BLUE_ICE));
    }

    #[test]
    fn blue_ice_refuses_without_spending_a_draw() {
        let cfg = blue_ice_config();
        for origin in [
            BlockPos::new(0, 63, 0),
            BlockPos::new(0, 45, 0),
            BlockPos::new(4, 30, 4),
        ] {
            let mut rng = seeded();
            let before = rng.clone();
            let mut volume = filled(WATER, 40);
            volume.seed(BlockPos::new(0, 31, 0), PACKED_ICE);
            assert!(
                !on_site(&mut volume, &mut rng, |site| place_blue_ice(
                    &cfg, site, origin
                )),
                "{origin} should be refused"
            );
            assert!(volume.writes.is_empty());
            assert_eq!(rng, before);
        }
    }

    fn magma_config(radius: i32) -> CompiledUnderwaterMagma {
        CompiledUnderwaterMagma {
            floor_search_range: 5,
            placement_radius_around_floor: radius,
            placement_probability_per_valid_position: 0.5,
            magma: MAGMA,
        }
    }

    #[test]
    fn underwater_magma_rolls_once_for_every_position_of_its_cube() {
        let cfg = magma_config(1);
        let mut volume = filled(STONE, 30);
        for x in -12..=12 {
            for z in -12..=12 {
                for y in 31..=40 {
                    volume.seed(BlockPos::new(x, y, z), WATER);
                }
            }
        }
        let mut rng = seeded();
        on_site(&mut volume, &mut rng, |site| {
            place_underwater_magma(&cfg, site, BlockPos::new(0, 34, 0))
        });

        let mut replay = seeded();
        for _ in 0..27 {
            replay.next_f32();
        }
        assert_eq!(rng, replay, "a radius of one is a cube of twenty-seven");

        assert!(volume.writes.iter().all(|(_, state)| *state == MAGMA));
        assert!(
            volume.writes.iter().all(|(pos, _)| {
                pos.x.abs() <= 1 && pos.z.abs() <= 1 && (29..=31).contains(&pos.y)
            }),
            "the cube is centred on the floor at y=30: {:?}",
            volume.writes
        );
    }

    #[test]
    fn underwater_magma_outside_water_draws_nothing() {
        let cfg = magma_config(1);
        let mut volume = filled(STONE, 40);
        let mut rng = seeded();
        let before = rng.clone();
        assert!(!on_site(&mut volume, &mut rng, |site| {
            place_underwater_magma(&cfg, site, BlockPos::new(0, 34, 0))
        }));
        assert!(volume.writes.is_empty());
        assert_eq!(rng, before);
    }

    fn freeze_config(climate: BiomeClimate) -> CompiledFreezeTopLayer {
        CompiledFreezeTopLayer {
            biomes: vec![climate],
            ice: ICE,
            snow: SNOW,
            snow_layers_8: VoxelId(15),
            snow_states: mask_of([SNOW]),
            cannot_support_snow: mask_of([ICE]),
            support_override_snow: StateMask::default(),
            tables: Arc::new(BlockTables {
                snowy: rustc_hash::FxHashMap::from_iter([(GRASS, SNOWY_GRASS)]),
                ..BlockTables::default()
            }),
        }
    }

    const COLD: BiomeClimate = BiomeClimate {
        base_temperature: 0.0,
        frozen: false,
        has_precipitation: true,
    };

    const WARM: BiomeClimate = BiomeClimate {
        base_temperature: 0.8,
        frozen: false,
        has_precipitation: true,
    };

    fn frozen_surface(climate: BiomeClimate) -> (CompiledFreezeTopLayer, BoxRegion) {
        let mut volume = shore(BoxRegion::arena());
        for x in 0..16 {
            for z in 0..16 {
                volume.seed(BlockPos::new(x, 62, z), GRASS);
                volume.set_height(x, z, 63);
            }
        }
        volume.seed(BlockPos::new(3, 62, 4), WATER);
        volume.seed(BlockPos::new(5, 62, 4), FLOWING_WATER);
        volume.seed(BlockPos::new(7, 62, 4), FALLING_WATER);
        (freeze_config(climate), volume)
    }

    #[test]
    fn a_cold_column_freezes_its_water_and_snows_on_its_ground() {
        let (cfg, mut volume) = frozen_surface(COLD);
        assert!(on_site(&mut volume, &mut seeded(), |site| {
            place_freeze_top_layer(&cfg, site, BlockPos::new(0, 0, 0))
        }));

        assert_eq!(volume.voxel_in_area(BlockPos::new(3, 62, 4)), ICE);
        for (x, flowing) in [(5, FLOWING_WATER), (7, FALLING_WATER)] {
            assert_eq!(
                volume.voxel_in_area(BlockPos::new(x, 62, 4)),
                flowing,
                "only a water source freezes"
            );
        }
        assert_eq!(
            volume.voxel_in_area(BlockPos::new(0, 63, 0)),
            SNOW,
            "the free position over the ground takes the layer"
        );
        assert_eq!(
            volume.voxel_in_area(BlockPos::new(0, 62, 0)),
            SNOWY_GRASS,
            "and the ground under it is marked"
        );
        assert!(
            volume.voxel_in_area(BlockPos::new(3, 63, 4)) != SNOW,
            "ice cannot support a snow layer"
        );
        assert!(
            volume
                .writes
                .iter()
                .all(|(pos, _)| (0..16).contains(&pos.x) && (0..16).contains(&pos.z)),
            "the footprint is the column and nothing else"
        );
    }

    #[test]
    fn a_warm_column_is_left_alone() {
        let (cfg, mut volume) = frozen_surface(WARM);
        assert!(on_site(&mut volume, &mut seeded(), |site| {
            place_freeze_top_layer(&cfg, site, BlockPos::new(0, 0, 0))
        }));
        assert!(volume.writes.is_empty());
    }

    #[test]
    fn height_cools_a_column_above_the_snow_line() {
        let climate = BiomeClimate {
            base_temperature: 0.16,
            frozen: false,
            has_precipitation: true,
        };
        assert!(!warm_enough_to_rain(&climate, BlockPos::new(0, 300, 0), 63));
        assert!(warm_enough_to_rain(&climate, BlockPos::new(0, 63, 0), 63));
    }
}
