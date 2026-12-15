use glam::IVec3;
use mcrs_minecraft_chunk::VoxelId;
use mcrs_minecraft_core::Direction;
use mcrs_minecraft_core::HeightmapName;
use mcrs_minecraft_numeric::lerp;
use mcrs_minecraft_random::Random;
use mcrs_minecraft_random::worldgen::WorldgenRandom;
use mcrs_minecraft_trig::Sine;
use mcrs_minecraft_worldgen_feature::placer::{Rule, Site, WorldGenVolume};
use mcrs_voxel::BlockPos;

const MAX_DIST_FROM_ORIGIN: i32 = 7;

#[derive(Clone, Debug)]
pub struct OreReplacement {
    pub target: Rule,
    pub state: VoxelId,
}

#[derive(Clone, Debug)]
pub struct CompiledOre {
    pub targets: Vec<OreReplacement>,
    pub size: i32,
    pub discard_chance_on_air_exposure: f32,
}

impl CompiledOre {
    #[must_use]
    pub fn replace_single_block(targets: Vec<OreReplacement>) -> Self {
        CompiledOre {
            targets,
            size: 0,
            discard_chance_on_air_exposure: 0.0,
        }
    }

    pub fn place_single<W: WorldGenVolume>(&self, site: &mut Site<'_, W>, at: BlockPos) -> bool {
        let here = site.get(at);
        self.replace_first_target(site, here, at);
        true
    }

    pub fn place_scattered<W: WorldGenVolume>(
        &self,
        site: &mut Site<'_, W>,
        origin: BlockPos,
    ) -> bool {
        let tries = site.rng.next_i32_bound(self.size + 1);
        for try_index in 0..tries {
            let spread = try_index.min(MAX_DIST_FROM_ORIGIN);
            let offset = IVec3::new(
                axis_offset(site.rng, spread),
                axis_offset(site.rng, spread),
                axis_offset(site.rng, spread),
            );
            let at = origin + offset;
            let state = site.get(at);
            self.replace_first_target(site, state, at);
        }
        true
    }

    fn replace_first_target<W: WorldGenVolume>(
        &self,
        site: &mut Site<'_, W>,
        state: VoxelId,
        at: BlockPos,
    ) -> bool {
        for target in &self.targets {
            if can_place_ore(self, site, target, state, at) {
                site.set(at, target.state);
                return true;
            }
        }
        false
    }
}

fn axis_offset(rng: &mut WorldgenRandom, max: i32) -> i32 {
    let drift = (rng.next_f32() - rng.next_f32()) * max as f32;
    (f64::from(drift) + 0.5).floor() as i32
}

#[derive(Default)]
pub struct OreScratch {
    spheres: Vec<[f64; 4]>,
    column_min_y: Vec<i32>,
    column_max_y: Vec<i32>,
}

pub fn place_modern_ore<W: WorldGenVolume>(
    cfg: &CompiledOre,
    site: &mut Site<'_, W>,
    origin: BlockPos,
    scratch: &mut OreScratch,
) -> bool {
    let (origin_x, origin_y, origin_z) = (origin.x, origin.y, origin.z);
    let size = cfg.size;
    let dir = site.rng.next_f32() * std::f32::consts::PI;
    let spread_xy = size as f32 / 8.0;
    let max_radius = f64::from((size as f32 / 16.0 * 2.0 + 1.0) / 2.0).ceil() as i32;
    let sin_dir = f64::from(dir).sin();
    let cos_dir = f64::from(dir).cos();
    let x0 = f64::from(origin_x) + sin_dir * f64::from(spread_xy);
    let x1 = f64::from(origin_x) - sin_dir * f64::from(spread_xy);
    let z0 = f64::from(origin_z) + cos_dir * f64::from(spread_xy);
    let z1 = f64::from(origin_z) - cos_dir * f64::from(spread_xy);
    let y0 = f64::from(origin_y + site.rng.next_i32_bound(3) - 2);
    let y1 = f64::from(origin_y + site.rng.next_i32_bound(3) - 2);

    let ceil_spread = f64::from(spread_xy).ceil() as i32;
    let x_start = origin_x - ceil_spread - max_radius;
    let y_start = origin_y - 2 - max_radius;
    let z_start = origin_z - ceil_spread - max_radius;
    let size_xz = 2 * (ceil_spread + max_radius);

    let reaches = site.any_height_at_least(
        HeightmapName::OceanFloorWg,
        x_start..x_start + size_xz,
        z_start..z_start + size_xz,
        y_start,
    );
    reaches
        && do_place(
            cfg,
            site,
            [x0, x1, z0, z1, y0, y1],
            [x_start, z_start],
            size_xz,
            scratch,
        )
}

fn do_place<W: WorldGenVolume>(
    cfg: &CompiledOre,
    site: &mut Site<'_, W>,
    [x0, x1, z0, z1, y0, y1]: [f64; 6],
    [x_start, z_start]: [i32; 2],
    size_xz: i32,
    scratch: &mut OreScratch,
) -> bool {
    let OreScratch {
        spheres,
        column_min_y,
        column_max_y,
    } = scratch;
    let size = cfg.size;
    let mut placed = 0u32;
    let largest_radius = fill_spheres(spheres, site.rng, size, [x0, x1, z0, z1, y0, y1]);
    let (dx, dy, dz) = (x1 - x0, y1 - y0, z1 - z0);
    let step_distance = (dx * dx + dy * dy + dz * dz).sqrt() / f64::from(size);
    drop_nested_spheres(spheres, step_distance, largest_radius);

    let extent = site.volume.extent();
    let lowest_y = extent.min_y;
    let highest_y = extent.min_y + extent.depth - 1;
    let grid_max_x = x_start + size_xz - 1;
    let grid_max_z = z_start + size_xz - 1;
    let columns = (size_xz.max(0) as usize).pow(2);
    column_min_y.clear();
    column_min_y.resize(columns, i32::MAX);
    column_max_y.clear();
    column_max_y.resize(columns, i32::MIN);
    let (mut touched_min_x, mut touched_max_x) = (size_xz, -1);
    let (mut touched_min_z, mut touched_max_z) = (size_xz, -1);

    for [xx, yy, zz, r] in spheres.iter().copied() {
        if r < 0.0 {
            continue;
        }
        let r_squared = r * r;
        let x_min = ((xx - r).floor() as i32).max(x_start);
        let z_min = ((zz - r).floor() as i32).max(z_start);
        let x_max = ((xx + r).floor() as i32).max(x_min).min(grid_max_x);
        let z_max = ((zz + r).floor() as i32).max(z_min).min(grid_max_z);
        touched_min_x = touched_min_x.min(x_min - x_start);
        touched_max_x = touched_max_x.max(x_max - x_start);
        touched_min_z = touched_min_z.min(z_min - z_start);
        touched_max_z = touched_max_z.max(z_max - z_start);

        for x in x_min..x_max + 1 {
            let dx = f64::from(x) + 0.5 - xx;
            let remaining_after_x = r_squared - dx * dx;
            if remaining_after_x <= 0.0 {
                continue;
            }
            let row_offset = (x - x_start) * size_xz - z_start;
            for z in z_min..z_max + 1 {
                let dz = f64::from(z) + 0.5 - zz;
                let remaining = remaining_after_x - dz * dz;
                if remaining <= 0.0 {
                    continue;
                }
                let half_span = remaining.sqrt();
                let y_low = ((yy - 0.5 - half_span).floor() as i32 + 1).max(lowest_y);
                let y_high = ((yy - 0.5 + half_span).ceil() as i32 - 1).min(highest_y);
                let index = (row_offset + z) as usize;
                if y_low <= y_high
                    && let (Some(min_y), Some(max_y)) =
                        (column_min_y.get_mut(index), column_max_y.get_mut(index))
                {
                    *min_y = (*min_y).min(y_low);
                    *max_y = (*max_y).max(y_high);
                }
            }
        }
    }

    for grid_x in touched_min_x..touched_max_x + 1 {
        let x = x_start + grid_x;
        for grid_z in touched_min_z..touched_max_z + 1 {
            let index = (grid_x * size_xz + grid_z) as usize;
            let (Some(&y_min), Some(&y_max)) = (column_min_y.get(index), column_max_y.get(index))
            else {
                continue;
            };
            if y_min == i32::MAX {
                continue;
            }
            let z = z_start + grid_z;
            for y in y_min..y_max + 1 {
                let pos = BlockPos::new(x, y, z);
                let current = site.get(pos);
                if cfg.replace_first_target(site, current, pos) {
                    placed += 1;
                }
            }
        }
    }

    placed > 0
}

fn fill_spheres(
    spheres: &mut Vec<[f64; 4]>,
    rng: &mut WorldgenRandom,
    size: i32,
    [x0, x1, z0, z1, y0, y1]: [f64; 6],
) -> f64 {
    spheres.clear();
    let mut largest_radius = 0.0f64;
    for i in 0..size.max(0) {
        let step = i as f32 / size as f32;
        let alpha = f64::from(step);
        let scale = rng.next_f64() * f64::from(size) / 16.0;
        let bulge = f64::from(Sine::Truncated.sin(f64::from(std::f32::consts::PI * step)) + 1.0);
        let radius = (bulge * scale + 1.0) / 2.0;
        spheres.push([
            lerp(alpha, x0, x1),
            lerp(alpha, y0, y1),
            lerp(alpha, z0, z1),
            radius,
        ]);
        largest_radius = largest_radius.max(radius);
    }
    largest_radius
}

fn drop_nested_spheres(spheres: &mut [[f64; 4]], step_distance: f64, largest_radius: f64) {
    let mut rest = spheres;
    while let Some((sphere, others)) = std::mem::take(&mut rest).split_first_mut() {
        rest = others;
        let radius = sphere[3];
        if radius <= 0.0 {
            continue;
        }
        for (gap, other) in (1u32..).zip(rest.iter_mut()) {
            let other_radius = other[3];
            if other_radius <= 0.0 {
                continue;
            }
            let distance = f64::from(gap) * step_distance;
            let dr = radius - other_radius;
            if dr * dr > distance * distance {
                if dr <= 0.0 {
                    sphere[3] = -1.0;
                    break;
                }
                other[3] = -1.0;
            }
            if distance > largest_radius {
                break;
            }
        }
    }
}

fn can_place_ore<W: WorldGenVolume>(
    cfg: &CompiledOre,
    site: &mut Site<'_, W>,
    target: &OreReplacement,
    state: VoxelId,
    pos: BlockPos,
) -> bool {
    if !target.target.test(state, pos.y, site.rng) {
        return false;
    }
    if should_skip_air_check(site.rng, cfg.discard_chance_on_air_exposure) {
        return true;
    }
    !is_adjacent_to_air(site, pos)
}

fn should_skip_air_check(rng: &mut WorldgenRandom, discard_chance_on_air_exposure: f32) -> bool {
    if discard_chance_on_air_exposure <= 0.0 {
        true
    } else if discard_chance_on_air_exposure >= 1.0 {
        false
    } else {
        rng.next_f32() >= discard_chance_on_air_exposure
    }
}

fn is_adjacent_to_air<W: WorldGenVolume>(site: &mut Site<'_, W>, pos: BlockPos) -> bool {
    Direction::ALL
        .into_iter()
        .any(|direction| site.is_air(pos + direction.normal()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use mcrs_minecraft_worldgen_feature::placer::{BoxRegion, DeniedAccesses, single_state};

    const STONE: VoxelId = VoxelId(1);
    const DEBRIS: VoxelId = VoxelId(2);
    const ORIGIN: BlockPos = BlockPos::new(0, 40, 0);
    const SEED: u64 = 0x5ca7_7e6d;

    fn rock() -> BoxRegion {
        BoxRegion::columns(2, -64, 319, STONE)
    }

    fn scatter(config: &CompiledOre, volume: &mut BoxRegion, rng: &mut WorldgenRandom) -> bool {
        let world = volume.world.clone();
        let mut denied = DeniedAccesses::default();
        let mut site = Site {
            volume,
            states: &world,
            denied: &mut denied,
            rng,
        };
        config.place_scattered(&mut site, ORIGIN)
    }

    fn config(discard_chance_on_air_exposure: f32) -> CompiledOre {
        CompiledOre {
            targets: vec![OreReplacement {
                target: Rule::MatchingStates(single_state(STONE)),
                state: DEBRIS,
            }],
            size: 3,
            discard_chance_on_air_exposure,
        }
    }

    #[test]
    fn every_try_costs_six_floats_and_lands_within_its_own_radius() {
        let config = config(1.0);
        let mut volume = rock();
        let mut rng = WorldgenRandom::new(SEED);
        assert!(scatter(&config, &mut volume, &mut rng));

        let mut replay = WorldgenRandom::new(SEED);
        let tries = replay.next_i32_bound(config.size + 1);
        for try_index in 0..tries {
            let spread = try_index.min(MAX_DIST_FROM_ORIGIN);
            for _ in 0..3 {
                let drift = (replay.next_f32() - replay.next_f32()) * spread as f32;
                assert!((f64::from(drift) + 0.5).floor().abs() as i32 <= spread);
            }
        }
        assert_eq!(rng, replay, "{tries} tries of six floats each");
        assert_eq!(volume.writes.len(), tries as usize);
        assert!(volume.writes.iter().all(|(_, state)| *state == DEBRIS));
    }

    #[test]
    fn the_first_try_sits_on_the_origin() {
        let config = config(1.0);
        let mut volume = rock();
        let mut rng = WorldgenRandom::new(SEED);
        scatter(&config, &mut volume, &mut rng);
        assert_eq!(volume.writes.first().map(|(at, _)| *at), Some(ORIGIN));
    }

    #[test]
    fn a_fractional_discard_chance_draws_once_per_candidate() {
        let config = config(0.5);
        let mut volume = rock();
        let mut rng = WorldgenRandom::new(SEED);
        scatter(&config, &mut volume, &mut rng);

        let mut replay = WorldgenRandom::new(SEED);
        let tries = replay.next_i32_bound(config.size + 1);
        for _ in 0..tries {
            for _ in 0..6 {
                replay.next_f32();
            }
            replay.next_f32();
        }
        assert_eq!(rng, replay);
    }

    #[test]
    fn a_zero_size_vein_draws_once_and_places_nothing() {
        let mut config = config(1.0);
        config.size = 0;
        let mut volume = rock();
        let mut rng = WorldgenRandom::new(SEED);
        assert!(scatter(&config, &mut volume, &mut rng));

        let mut replay = WorldgenRandom::new(SEED);
        replay.next_i32_bound(1);
        assert_eq!(rng, replay);
        assert!(volume.writes.is_empty());
    }
}

#[cfg(test)]
mod replace_single_block_tests {
    use super::*;
    use mcrs_minecraft_chunk::VoxelId;
    use mcrs_minecraft_random::worldgen::WorldgenRandom;
    use mcrs_minecraft_worldgen_feature::placer::{
        BoxRegion, DeniedAccesses, Rule, WorldStates, mask_of,
    };

    const STONE: VoxelId = VoxelId(1);
    const DEEPSLATE: VoxelId = VoxelId(2);
    const GOLD: VoxelId = VoxelId(3);
    const IRON: VoxelId = VoxelId(4);

    fn volume(fill: VoxelId) -> BoxRegion {
        let mut volume = BoxRegion::new(BlockPos::new(0, 0, 0), BlockPos::new(3, 3, 3), fill);
        volume.world = WorldStates::default();
        volume
    }

    fn config() -> CompiledOre {
        CompiledOre::replace_single_block(vec![
            OreReplacement {
                target: Rule::MatchingStates(mask_of([STONE])),
                state: GOLD,
            },
            OreReplacement {
                target: Rule::MatchingStates(mask_of([DEEPSLATE])),
                state: IRON,
            },
        ])
    }

    #[test]
    fn the_first_matching_rule_writes_and_the_rest_are_not_tested() {
        let mut volume = volume(STONE);
        let mut rng = WorldgenRandom::new(1);
        let world = volume.world.clone();
        let mut denied = DeniedAccesses::default();
        let mut site = Site {
            volume: &mut volume,
            states: &world,
            denied: &mut denied,
            rng: &mut rng,
        };
        assert!(config().place_single(&mut site, BlockPos::new(1, 1, 1)));
        assert_eq!(volume.voxel_in_area(BlockPos::new(1, 1, 1)), GOLD);
    }
}
