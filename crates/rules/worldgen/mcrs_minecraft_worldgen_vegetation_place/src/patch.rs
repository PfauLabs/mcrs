use glam::IVec3;
use mcrs_minecraft_block::StateMask;
use mcrs_minecraft_core::CaveSurface;
use mcrs_minecraft_random::Random;
use mcrs_minecraft_value_provider::IntProvider;
use mcrs_minecraft_worldgen_feature::placer::{
    DecoratorBuffers, Site, TreeBuffers, WorldGenVolume,
};
use mcrs_voxel::BlockPos;

use std::sync::Arc;

use mcrs_minecraft_worldgen_tree_place::provider::StateProvider;
use mcrs_minecraft_worldgen_tree_place::tables::BlockTables;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PatchWater {
    Dry,
    Waterlogged,
}

#[derive(Clone, Debug)]
pub struct CompiledVegetationPatch {
    pub replaceable: StateMask,
    pub ground_state: StateProvider,
    pub surface: CaveSurface,
    pub depth: IntProvider,
    pub extra_bottom_block_chance: f32,
    pub vertical_range: i32,
    pub vegetation_chance: f32,
    pub xz_radius: IntProvider,
    pub extra_edge_column_chance: f32,
    pub water: PatchWater,
    pub tables: Arc<BlockTables>,
}

pub fn place_vegetation_patch<W>(
    config: &CompiledVegetationPatch,
    site: &mut Site<'_, W>,
    buffers: &mut TreeBuffers,
    origin: BlockPos,
    mut place_vegetation: impl FnMut(&mut Site<'_, W>, BlockPos) -> bool,
) -> bool
where
    W: WorldGenVolume,
{
    let x_radius = config.xz_radius.sample(site.rng) + 1;
    let z_radius = config.xz_radius.sample(site.rng) + 1;
    let surface = place_ground_patch(config, site, buffers, origin, x_radius, z_radius);
    for position in surface {
        if config.vegetation_chance > 0.0 && site.rng.next_f32() < config.vegetation_chance {
            grow(config, site, *position, &mut place_vegetation);
        }
    }
    !surface.is_empty()
}

fn inwards(surface: CaveSurface) -> IVec3 {
    match surface {
        CaveSurface::Ceiling => IVec3::Y,
        CaveSurface::Floor => IVec3::NEG_Y,
    }
}

fn place_ground_patch<'b, W>(
    config: &CompiledVegetationPatch,
    site: &mut Site<'_, W>,
    buffers: &'b mut TreeBuffers,
    origin: BlockPos,
    x_radius: i32,
    z_radius: i32,
) -> &'b [BlockPos]
where
    W: WorldGenVolume,
{
    let TreeBuffers {
        logs: found,
        leaves: surface,
        roots: flooded,
        decorator: DecoratorBuffers { order, .. },
        ..
    } = buffers;
    let inwards = inwards(config.surface);
    found.clear();
    for dx in -x_radius..=x_radius {
        let x_edge = dx == -x_radius || dx == x_radius;
        for dz in -z_radius..=z_radius {
            let z_edge = dz == -z_radius || dz == z_radius;
            if x_edge && z_edge {
                continue;
            }
            if (x_edge || z_edge)
                && (config.extra_edge_column_chance == 0.0
                    || site.rng.next_f32() > config.extra_edge_column_chance)
            {
                continue;
            }

            let mut pos = origin + IVec3::new(dx, 0, dz);
            let mut steps = 0;
            while site.is_air(pos) && steps < config.vertical_range {
                pos += inwards;
                steps += 1;
            }
            let mut steps = 0;
            while !site.is_air(pos) && steps < config.vertical_range {
                pos -= inwards;
                steps += 1;
            }

            let below = pos + inwards;
            if !site.is_air(pos) || {
                let support = site.get(below);
                !site.states.sturdy_up.contains(support.0 as usize)
            } {
                continue;
            }
            let mut depth = config.depth.sample(site.rng);
            if config.extra_bottom_block_chance > 0.0
                && site.rng.next_f32() < config.extra_bottom_block_chance
            {
                depth += 1;
            }
            if place_ground(config, site, below, depth) {
                found.push(below);
            }
        }
    }

    order.java_order(found, surface);
    if config.water == PatchWater::Dry {
        return surface;
    }
    let waterlogging = &config.tables.waterlogging;
    surface.retain(|pos| !exposed(site, *pos));
    order.java_order(surface, flooded);
    for pos in flooded.iter() {
        site.set(*pos, waterlogging.water);
    }
    flooded
}

fn place_ground<W>(
    config: &CompiledVegetationPatch,
    site: &mut Site<'_, W>,
    start: BlockPos,
    depth: i32,
) -> bool
where
    W: WorldGenVolume,
{
    let inwards = inwards(config.surface);
    let mut at = start;
    for placed in 0..depth {
        let to_place = config.ground_state.state(site, at);
        let current = site.get(at);
        if site.states.block_of(to_place) == site.states.block_of(current) {
            continue;
        }
        if !config.replaceable.contains(current.0 as usize) {
            return placed != 0;
        }
        site.set(at, to_place);
        at += inwards;
    }
    true
}

const EXPOSED_SIDES: [IVec3; 5] = [
    IVec3::new(0, 0, -1),
    IVec3::new(1, 0, 0),
    IVec3::new(0, 0, 1),
    IVec3::new(-1, 0, 0),
    IVec3::new(0, -1, 0),
];

fn exposed<W: WorldGenVolume>(site: &mut Site<'_, W>, pos: BlockPos) -> bool {
    EXPOSED_SIDES.iter().any(|side| {
        let state = site.get(pos + *side);
        !site.states.sturdy_up.contains(state.0 as usize)
    })
}

fn grow<W>(
    config: &CompiledVegetationPatch,
    site: &mut Site<'_, W>,
    position: BlockPos,
    mut place_vegetation: impl FnMut(&mut Site<'_, W>, BlockPos) -> bool,
) where
    W: WorldGenVolume,
{
    let outwards = -inwards(config.surface);
    if config.water == PatchWater::Dry {
        place_vegetation(site, position + outwards);
        return;
    }
    let waterlogging = &config.tables.waterlogging;
    if !place_vegetation(site, position - IVec3::Y + outwards) {
        return;
    }
    if let Some(&flooded) = waterlogging.flooded.get(&site.get(position).0) {
        site.set(position, flooded);
    }
}

#[cfg(test)]
mod tests {
    use mcrs_minecraft_worldgen_feature::placer::{DeniedAccesses, mask_of};

    use mcrs_minecraft_block_key::block_keys::Block;
    use mcrs_minecraft_random::worldgen::WorldgenRandom;

    use super::*;
    use mcrs_minecraft_chunk::VoxelId;
    use mcrs_minecraft_worldgen_feature::placer::BoxRegion;
    use mcrs_minecraft_worldgen_tree_place::tables::Waterlogging;
    use rustc_hash::FxHashMap as HashMap;

    const STONE: VoxelId = VoxelId(1);
    const MOSS: VoxelId = VoxelId(2);
    const WATER: VoxelId = VoxelId(3);
    const DRY: VoxelId = VoxelId(4);
    const WET: VoxelId = VoxelId(5);

    const FLOOR_TOP: i32 = 40;
    const ORIGIN: BlockPos = BlockPos::new(0, 44, 0);
    const SEED: u64 = 0x5eed_0f0f;

    fn config() -> CompiledVegetationPatch {
        CompiledVegetationPatch {
            replaceable: mask_of([STONE]),
            ground_state: StateProvider::Simple(MOSS),
            surface: CaveSurface::Floor,
            depth: IntProvider::Constant(1),
            extra_bottom_block_chance: 0.0,
            vertical_range: 5,
            vegetation_chance: 0.8,
            xz_radius: IntProvider::uniform(2, 3),
            extra_edge_column_chance: 0.0,
            water: PatchWater::Dry,
            tables: Arc::new(BlockTables::default()),
        }
    }

    fn flat_world() -> BoxRegion {
        let mut volume = BoxRegion::arena();
        volume.world.sturdy_up = mask_of([STONE, MOSS, DRY, WET]);
        volume.world.block_of_state = Block::ALL.iter().take(64).map(|block| block.id()).collect();
        for x in -12..=12 {
            for z in -12..=12 {
                for y in 0..=FLOOR_TOP {
                    volume.seed(BlockPos::new(x, y, z), STONE);
                }
            }
        }
        volume
    }

    fn patch(
        config: &CompiledVegetationPatch,
        volume: &mut BoxRegion,
        rng: &mut WorldgenRandom,
        origin: BlockPos,
        place_vegetation: impl FnMut(&mut Site<'_, BoxRegion>, BlockPos) -> bool,
    ) -> bool {
        let world = volume.world.clone();
        let mut denied = DeniedAccesses::default();
        let mut site = Site {
            volume,
            states: &world,
            denied: &mut denied,
            rng,
        };
        place_vegetation_patch(
            config,
            &mut site,
            &mut TreeBuffers::default(),
            origin,
            place_vegetation,
        )
    }

    fn radii(rng: &mut WorldgenRandom, config: &CompiledVegetationPatch) -> (i32, i32) {
        (
            config.xz_radius.sample(rng) + 1,
            config.xz_radius.sample(rng) + 1,
        )
    }

    #[test]
    fn a_floor_patch_lays_moss_over_the_interior_and_seeds_it() {
        let config = config();
        let mut volume = flat_world();
        let mut rng = WorldgenRandom::new(SEED);
        let mut seeded: Vec<BlockPos> = Vec::new();

        assert!(patch(&config, &mut volume, &mut rng, ORIGIN, |_, at| {
            seeded.push(at);
            true
        }));

        let mut replay = WorldgenRandom::new(SEED);
        let (x_radius, z_radius) = radii(&mut replay, &config);
        let interior = ((2 * x_radius - 1) * (2 * z_radius - 1)) as usize;
        for _ in 0..interior {
            config.depth.sample(&mut replay);
        }
        let mut grown = 0;
        for _ in 0..interior {
            if replay.next_f32() < config.vegetation_chance {
                grown += 1;
            }
        }
        assert_eq!(
            rng, replay,
            "two radii, {interior} depths, {interior} rolls"
        );
        assert_eq!(seeded.len(), grown);

        let written = volume.writes;
        let moss: Vec<_> = written.iter().filter(|(_, state)| *state == MOSS).collect();
        assert_eq!(moss.len(), interior, "one ground block per accepted column");
        assert!(
            moss.iter().all(|(pos, _)| pos.y == FLOOR_TOP),
            "the patch sits on the floor's top layer: {moss:?}"
        );
        assert!(
            seeded
                .iter()
                .all(|at| at.y == FLOOR_TOP + 1 && at.x.abs() < x_radius && at.z.abs() < z_radius),
            "vegetation goes one block out from the ground it grows on: {seeded:?}"
        );
    }

    #[test]
    fn the_edge_columns_each_cost_one_draw() {
        let mut config = config();
        config.extra_edge_column_chance = 0.35;
        config.vegetation_chance = 0.0;
        let mut volume = flat_world();
        let mut rng = WorldgenRandom::new(SEED);
        assert!(patch(&config, &mut volume, &mut rng, ORIGIN, |_, _| true));

        let mut replay = WorldgenRandom::new(SEED);
        let (x_radius, z_radius) = radii(&mut replay, &config);
        let mut accepted = 0;
        for dx in -x_radius..=x_radius {
            let x_edge = dx == -x_radius || dx == x_radius;
            for dz in -z_radius..=z_radius {
                let z_edge = dz == -z_radius || dz == z_radius;
                if x_edge && z_edge {
                    continue;
                }
                if (x_edge || z_edge) && replay.next_f32() > config.extra_edge_column_chance {
                    continue;
                }
                accepted += 1;
                config.depth.sample(&mut replay);
            }
        }
        assert_eq!(rng, replay, "one roll per edge column, then a depth each");
        assert_eq!(
            volume
                .writes
                .iter()
                .filter(|(_, state)| *state == MOSS)
                .count(),
            accepted
        );
    }

    #[test]
    fn a_floor_the_patch_may_not_replace_stays_bare() {
        let mut config = config();
        config.replaceable = StateMask::default();
        let mut volume = flat_world();
        let mut rng = WorldgenRandom::new(SEED);

        assert!(!patch(
            &config,
            &mut volume,
            &mut rng,
            ORIGIN,
            |_, _| panic!("nothing was seeded")
        ));

        let mut replay = WorldgenRandom::new(SEED);
        let (x_radius, z_radius) = radii(&mut replay, &config);
        for _ in 0..(2 * x_radius - 1) * (2 * z_radius - 1) {
            config.depth.sample(&mut replay);
        }
        assert_eq!(rng, replay);
        assert!(volume.writes.is_empty());
    }

    #[test]
    fn ground_that_is_already_the_patch_block_is_not_rewritten() {
        let config = config();
        let mut volume = flat_world();
        for x in -12..=12 {
            for z in -12..=12 {
                volume.seed(BlockPos::new(x, FLOOR_TOP, z), MOSS);
            }
        }
        let mut rng = WorldgenRandom::new(SEED);
        assert!(patch(&config, &mut volume, &mut rng, ORIGIN, |_, _| true));
        assert!(volume.writes.is_empty(), "{:?}", volume.writes);
    }

    #[test]
    fn a_waterlogged_patch_floods_its_enclosed_ground() {
        let mut config = config();
        config.ground_state = StateProvider::Simple(DRY);
        config.replaceable = mask_of([STONE]);
        config.depth = IntProvider::Constant(2);
        config.water = PatchWater::Waterlogged;
        config.tables = Arc::new(BlockTables {
            waterlogging: Waterlogging {
                water: WATER,
                flooded: HashMap::from_iter([(DRY.0, WET)]),
            },
            ..BlockTables::default()
        });

        let mut volume = flat_world();
        let mut rng = WorldgenRandom::new(SEED);
        let mut seeded: Vec<BlockPos> = Vec::new();
        assert!(patch(
            &config,
            &mut volume,
            &mut rng,
            ORIGIN,
            |site: &mut Site<'_, BoxRegion>, at: BlockPos| {
                seeded.push(at);
                site.set(at, DRY);
                true
            }
        ));

        let water: Vec<_> = volume
            .writes
            .iter()
            .filter(|(_, state)| *state == WATER)
            .map(|(pos, _)| *pos)
            .collect();
        assert!(!water.is_empty());
        assert!(
            water.iter().all(|pos| pos.y == FLOOR_TOP),
            "the pool replaces the top ground layer: {water:?}"
        );
        assert!(
            seeded.iter().all(|at| water.contains(at)),
            "vegetation lands in the water blocks: {seeded:?}"
        );
        assert_eq!(
            volume
                .writes
                .iter()
                .filter(|(_, state)| *state == WET)
                .count(),
            seeded.len(),
            "each seeded block was waterlogged"
        );
    }

    #[test]
    fn a_ceiling_patch_climbs_to_the_roof() {
        let mut config = config();
        config.surface = CaveSurface::Ceiling;
        config.vegetation_chance = 0.0;

        let mut volume = flat_world();
        volume.clear();
        const ROOF: i32 = 50;
        for x in -12..=12 {
            for z in -12..=12 {
                for y in ROOF..=ROOF + 3 {
                    volume.seed(BlockPos::new(x, y, z), STONE);
                }
            }
        }
        let mut rng = WorldgenRandom::new(SEED);
        assert!(patch(
            &config,
            &mut volume,
            &mut rng,
            BlockPos::new(0, ROOF - 4, 0),
            |_, _| true
        ));
        assert!(
            volume
                .writes
                .iter()
                .all(|(pos, state)| *state == MOSS && pos.y == ROOF),
            "{:?}",
            volume.writes
        );
    }
}
