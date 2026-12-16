use glam::IVec3;
use mcrs_minecraft_chunk::VoxelId;
use mcrs_minecraft_core::Direction;
use mcrs_minecraft_random::Random;
use mcrs_minecraft_worldgen_feature::placer::{Site, StateMask, WorldGenVolume};
use mcrs_voxel::BlockPos;

const MAX_HORIZONTAL_SPREAD: i32 = 8;
const MAX_BRANCHING_DEPTH: i32 = 4;

#[derive(Clone, Debug)]
pub struct CompiledChorusPlant {
    pub supports: StateMask,
    pub plant_or_flower: StateMask,
    pub plant_by_connections: [VoxelId; 64],
    pub flower_age5: VoxelId,
}

pub(crate) fn connection_index(
    down: bool,
    up: bool,
    north: bool,
    east: bool,
    south: bool,
    west: bool,
) -> usize {
    usize::from(down) << 5
        | usize::from(up) << 4
        | usize::from(north) << 3
        | usize::from(east) << 2
        | usize::from(south) << 1
        | usize::from(west)
}

pub fn place_chorus_plant<W: WorldGenVolume>(
    cfg: &CompiledChorusPlant,
    site: &mut Site<'_, W>,
    at: BlockPos,
) -> bool {
    if !site.is_air(at) || !site.holds(&cfg.supports, at - IVec3::Y) {
        return false;
    }
    connect(cfg, site, at);
    grow(cfg, site, at, at, 0);
    true
}

fn grow<W: WorldGenVolume>(
    cfg: &CompiledChorusPlant,
    site: &mut Site<'_, W>,
    current: BlockPos,
    start: BlockPos,
    depth: i32,
) {
    let mut height = site.rng.next_i32_bound(4) + 1;
    if depth == 0 {
        height += 1;
    }

    for step in 1..=height {
        let target = BlockPos::new(current.x, current.y + step, current.z);
        if !neighbours_empty(site, target, None) {
            return;
        }
        connect(cfg, site, target);
        connect(cfg, site, target - IVec3::Y);
    }

    let mut placed_stem = false;
    if depth < MAX_BRANCHING_DEPTH {
        let mut stems = site.rng.next_i32_bound(4);
        if depth == 0 {
            stems += 1;
        }
        for _ in 0..stems {
            let facing = site.rng.next_i32_bound(4) as usize;
            let Some(side) = Direction::HORIZONTAL.get(facing) else {
                continue;
            };
            let target = current + side.normal() + IVec3::Y * height;
            let below = target - IVec3::Y;
            if (target.x - start.x).abs() < MAX_HORIZONTAL_SPREAD
                && (target.z - start.z).abs() < MAX_HORIZONTAL_SPREAD
                && site.is_air(target)
                && site.is_air(below)
                && neighbours_empty(site, target, Some(facing ^ 2))
            {
                placed_stem = true;
                connect(cfg, site, target);
                connect(cfg, site, BlockPos::new(current.x, target.y, current.z));
                grow(cfg, site, target, start, depth + 1);
            }
        }
    }

    if !placed_stem {
        let tip = BlockPos::new(current.x, current.y + height, current.z);
        site.set(tip, cfg.flower_age5);
    }
}

fn neighbours_empty<W: WorldGenVolume>(
    site: &mut Site<'_, W>,
    pos: BlockPos,
    ignore: Option<usize>,
) -> bool {
    Direction::HORIZONTAL
        .iter()
        .enumerate()
        .all(|(index, side)| ignore == Some(index) || site.is_air(pos + side.normal()))
}

fn connect<W: WorldGenVolume>(cfg: &CompiledChorusPlant, site: &mut Site<'_, W>, pos: BlockPos) {
    let joins = |site: &mut Site<'_, W>, x: i32, y: i32, z: i32| {
        site.holds(&cfg.plant_or_flower, BlockPos::new(x, y, z))
    };
    let below = site.get(pos - IVec3::Y);
    let down =
        cfg.plant_or_flower.contains(below.0 as usize) || cfg.supports.contains(below.0 as usize);
    let index = connection_index(
        down,
        joins(site, pos.x, pos.y + 1, pos.z),
        joins(site, pos.x, pos.y, pos.z - 1),
        joins(site, pos.x + 1, pos.y, pos.z),
        joins(site, pos.x, pos.y, pos.z + 1),
        joins(site, pos.x - 1, pos.y, pos.z),
    );
    if let Some(&state) = cfg.plant_by_connections.get(index) {
        site.set(pos, state);
    }
}

#[cfg(test)]
mod tests {
    use mcrs_minecraft_worldgen_feature::placer::{DeniedAccesses, mask_of};

    use mcrs_minecraft_random::worldgen::WorldgenRandom;

    use super::*;
    use mcrs_minecraft_worldgen_feature::placer::BoxRegion;

    const END_STONE: VoxelId = VoxelId(1);
    const PLANT_BASE: u16 = 64;
    const FLOWER: VoxelId = VoxelId(128);
    const ORIGIN: BlockPos = BlockPos::new(8, 70, 8);

    fn config() -> CompiledChorusPlant {
        let mut plant_by_connections = [VoxelId(0); 64];
        for (index, slot) in plant_by_connections.iter_mut().enumerate() {
            *slot = VoxelId(PLANT_BASE + index as u16);
        }
        CompiledChorusPlant {
            supports: mask_of([END_STONE.0]),
            plant_or_flower: mask_of((PLANT_BASE..PLANT_BASE + 64).chain([FLOWER.0])),
            plant_by_connections,
            flower_age5: FLOWER,
        }
    }

    fn island() -> BoxRegion {
        let mut volume = BoxRegion::arena();
        for x in ORIGIN.x - 12..=ORIGIN.x + 12 {
            for z in ORIGIN.z - 12..=ORIGIN.z + 12 {
                volume.seed(BlockPos::new(x, ORIGIN.y - 1, z), END_STONE);
            }
        }
        volume
    }

    fn place(
        cfg: &CompiledChorusPlant,
        volume: &mut BoxRegion,
        rng: &mut WorldgenRandom,
        at: BlockPos,
    ) -> bool {
        let world = volume.world.clone();
        let mut denied = DeniedAccesses::default();
        let mut site = Site {
            volume,
            states: &world,
            denied: &mut denied,
            rng,
        };
        place_chorus_plant(cfg, &mut site, at)
    }

    #[test]
    fn a_refused_origin_draws_nothing() {
        let cfg = config();
        let mut volume = island();
        volume.seed(BlockPos::new(ORIGIN.x, ORIGIN.y, ORIGIN.z), END_STONE);
        let mut rng = WorldgenRandom::new(3);
        let before = rng.clone();
        assert!(!place(&cfg, &mut volume, &mut rng, ORIGIN));
        assert_eq!(rng, before);
        assert!(volume.writes.is_empty());

        let mut bare = BoxRegion::arena();
        let mut rng = WorldgenRandom::new(3);
        assert!(!place(&cfg, &mut bare, &mut rng, ORIGIN));
        assert_eq!(rng, before);
    }

    #[test]
    fn a_blocked_column_spends_one_draw_and_writes_only_the_root() {
        let cfg = config();
        let mut volume = island();
        volume.seed(
            BlockPos::new(ORIGIN.x + 1, ORIGIN.y + 1, ORIGIN.z),
            END_STONE,
        );
        let mut rng = WorldgenRandom::new(0x00c0_ffee);
        assert!(place(&cfg, &mut volume, &mut rng, ORIGIN));

        let mut replay = WorldgenRandom::new(0x00c0_ffee);
        replay.next_i32_bound(4);
        assert_eq!(
            rng, replay,
            "the height, and nothing after the early return"
        );
        assert_eq!(volume.writes.len(), 1);
        assert_eq!(
            volume.writes[0],
            (
                ORIGIN,
                VoxelId(
                    PLANT_BASE + connection_index(true, false, false, false, false, false) as u16
                )
            )
        );
    }

    #[test]
    fn an_open_plant_stays_within_the_spread_and_flowers() {
        let cfg = config();
        for seed in 0..8u64 {
            let mut volume = island();
            let mut rng = WorldgenRandom::new(seed);
            assert!(place(&cfg, &mut volume, &mut rng, ORIGIN));
            assert!(
                volume.writes.iter().any(|(_, state)| *state == FLOWER),
                "seed {seed} grew no flower"
            );
            for (pos, _) in &volume.writes {
                let (x, y, z) = (pos.x, pos.y, pos.z);
                assert!(
                    (x - ORIGIN.x).abs() <= MAX_HORIZONTAL_SPREAD
                        && (z - ORIGIN.z).abs() <= MAX_HORIZONTAL_SPREAD,
                    "seed {seed} wrote at {x},{y},{z}, outside the spread"
                );
            }
        }
    }

    mod exhaustive {
        use super::*;

        #[test]
        fn an_open_plant_stays_within_the_spread_and_flowers() {
            let cfg = config();
            for seed in 0..64u64 {
                let mut volume = island();
                let mut rng = WorldgenRandom::new(seed);
                assert!(place(&cfg, &mut volume, &mut rng, ORIGIN));
                assert!(
                    volume.writes.iter().any(|(_, state)| *state == FLOWER),
                    "seed {seed} grew no flower"
                );
                for (pos, _) in &volume.writes {
                    let (x, y, z) = (pos.x, pos.y, pos.z);
                    assert!(
                        (x - ORIGIN.x).abs() <= MAX_HORIZONTAL_SPREAD
                            && (z - ORIGIN.z).abs() <= MAX_HORIZONTAL_SPREAD,
                        "seed {seed} wrote at {x},{y},{z}, outside the spread"
                    );
                }
            }
        }
    }
}
