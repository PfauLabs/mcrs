use glam::IVec3;
use mcrs_minecraft_chunk::VoxelId;
use mcrs_minecraft_random::Random;
use mcrs_voxel::BlockPos;

use crate::placement::{PlacementModifier, VerticalDirection};
use mcrs_minecraft_biome::biome_climate::biome_info_noise;
use mcrs_minecraft_core::HeightmapName;
use mcrs_minecraft_value_provider::BoundedIntProvider;

use super::{Predicate, Site, WorldGenVolume};

pub type Modifier = PlacementModifier<Predicate>;

impl PlacementModifier<Predicate> {
    pub(super) fn apply<W: WorldGenVolume, R: Random>(
        &self,
        site: &mut Site<'_, W, R>,
        origin: BlockPos,
        carries: &impl Fn(u16) -> bool,
        out: &mut Vec<BlockPos>,
    ) {
        match self {
            Self::BlockPredicateFilter { predicate } => {
                out.extend(predicate.test(site, origin).then_some(origin));
            }
            Self::RarityFilter { chance } => {
                out.extend((site.rng.next_f32() < 1.0 / chance.0 as f32).then_some(origin));
            }
            Self::RandomChance { chance } => {
                out.extend((site.rng.next_f32() < chance.0 as f32).then_some(origin));
            }
            Self::SurfaceRelativeThresholdFilter {
                heightmap,
                min_inclusive,
                max_inclusive,
            } => {
                let surface = i64::from(site.height(*heightmap, origin.x, origin.z));
                let range =
                    surface + i64::from(min_inclusive.0)..=surface + i64::from(max_inclusive.0);
                out.extend(range.contains(&i64::from(origin.y)).then_some(origin));
            }
            Self::SurfaceWaterDepthFilter { max_water_depth } => {
                let floor = site.height(HeightmapName::OceanFloor, origin.x, origin.z);
                let surface = site.height(HeightmapName::WorldSurface, origin.x, origin.z);
                out.extend((surface - floor <= *max_water_depth).then_some(origin));
            }
            Self::Biome {} => out.extend(carries(site.biome(origin)).then_some(origin)),
            Self::Count { count } => push_repeated(out, origin, count.sample(site.rng)),
            Self::NoiseBasedCount {
                noise_to_count_ratio,
                noise_factor,
                noise_offset,
            } => {
                let count =
                    noise_based_count(origin, *noise_to_count_ratio, *noise_factor, *noise_offset);
                push_repeated(out, origin, count);
            }
            Self::NoiseThresholdCount {
                noise_level,
                below_noise,
                above_noise,
            } => {
                let count = noise_threshold_count(origin, *noise_level, *below_noise, *above_noise);
                push_repeated(out, origin, count);
            }
            Self::CountOnEveryLayer { count } => count_on_every_layer(site, origin, count, out),
            Self::Cuboid {
                xz_size,
                y_size,
                include_edges,
                include_interior,
            } => {
                let height = y_size.sample(site.rng);
                let size = [xz_size.sample(site.rng), height, xz_size.sample(site.rng)];
                push_cuboid(origin, size, *include_edges, *include_interior, out);
            }
            Self::EnvironmentScan {
                direction_of_search,
                target_condition,
                allowed_search_condition,
                max_steps,
            } => environment_scan(
                site,
                origin,
                *direction_of_search,
                target_condition,
                allowed_search_condition.as_ref(),
                max_steps.0,
                out,
            ),
            Self::Heightmap { heightmap } => out.extend(surface_top(site, *heightmap, origin)),
            Self::HeightRange { height } => {
                let y = height.sample(site.rng, site.volume.extent());
                out.push(BlockPos::new(origin.x, y, origin.z));
            }
            Self::InSquare {} => {
                let x = site.rng.next_i32_bound(16) + origin.x;
                let z = site.rng.next_i32_bound(16) + origin.z;
                out.push(BlockPos::new(x, origin.y, z));
            }
            Self::Offset { x, y, z } => {
                let rng = &mut *site.rng;
                out.push(origin + IVec3::new(x.sample(rng), y.sample(rng), z.sample(rng)));
            }
            Self::RandomlySelected { placements } => {
                let chosen = site.rng.next_i32_bound(placements.0.len() as i32) as usize;
                if let Some(placement) = placements.0.get(chosen) {
                    placement.apply(site, origin, carries, out);
                }
            }
            Self::FixedPlacement { positions } => push_fixed_in_chunk(origin, &positions.0, out),
        }
    }
}

fn noise_based_count(
    origin: BlockPos,
    noise_to_count_ratio: i32,
    noise_factor: f64,
    noise_offset: f64,
) -> i32 {
    let x = f64::from(origin.x) / noise_factor;
    let noise = biome_info_noise(x, f64::from(origin.z) / noise_factor);
    ((noise + noise_offset) * f64::from(noise_to_count_ratio)).ceil() as i32
}

fn noise_threshold_count(
    origin: BlockPos,
    noise_level: f64,
    below_noise: i32,
    above_noise: i32,
) -> i32 {
    let noise = biome_info_noise(f64::from(origin.x) / 200.0, f64::from(origin.z) / 200.0);
    if noise < noise_level {
        below_noise
    } else {
        above_noise
    }
}

fn count_on_every_layer<W: WorldGenVolume, R: Random>(
    site: &mut Site<'_, W, R>,
    origin: BlockPos,
    count: &BoundedIntProvider<0, 256>,
    out: &mut Vec<BlockPos>,
) {
    let mut layer = 0;
    loop {
        let mut found_any = false;
        let mut i = 0;
        while i < count.sample(site.rng) {
            let x = site.rng.next_i32_bound(16) + origin.x;
            let z = site.rng.next_i32_bound(16) + origin.z;
            let start = site.height(HeightmapName::MotionBlocking, x, z);
            if let Some(y) = on_ground_y(site, x, start, z, layer) {
                out.push(BlockPos::new(x, y, z));
                found_any = true;
            }
            i += 1;
        }
        layer += 1;
        if !found_any {
            break;
        }
    }
}

fn push_cuboid(
    origin: BlockPos,
    [width, height, length]: [i32; 3],
    include_edges: bool,
    include_interior: bool,
    out: &mut Vec<BlockPos>,
) {
    for x in 0..width {
        let x_face = x == 0 || x == width - 1;
        for y in 0..height {
            let y_face = y == 0 || y == height - 1;
            for z in 0..length {
                let z_face = z == 0 || z == length - 1;
                let on_edge = x_face && y_face || z_face && y_face || x_face && z_face;
                let on_face = x_face || y_face || z_face;
                if (include_edges || !on_edge) && (include_interior || on_face) {
                    out.push(BlockPos::new(x + origin.x, y + origin.y, z + origin.z));
                }
            }
        }
    }
}

fn environment_scan<W: WorldGenVolume, R>(
    site: &mut Site<'_, W, R>,
    origin: BlockPos,
    direction_of_search: VerticalDirection,
    target_condition: &Predicate,
    allowed_search_condition: Option<&Predicate>,
    max_steps: i32,
    out: &mut Vec<BlockPos>,
) {
    let allowed =
        |site: &mut Site<'_, W, R>, pos| allowed_search_condition.is_none_or(|p| p.test(site, pos));
    if !allowed(site, origin) {
        return;
    }
    let step = match direction_of_search {
        VerticalDirection::Up => 1,
        VerticalDirection::Down => -1,
    };
    let extent = site.volume.extent();
    let mut pos = origin;
    for _ in 0..max_steps {
        if target_condition.test(site, pos) {
            out.push(pos);
            return;
        }
        pos.y += step;
        if !extent.contains(pos.y) {
            return;
        }
        if !allowed(site, pos) {
            break;
        }
    }
    if target_condition.test(site, pos) {
        out.push(pos);
    }
}

fn surface_top<W: WorldGenVolume, R>(
    site: &mut Site<'_, W, R>,
    heightmap: HeightmapName,
    origin: BlockPos,
) -> Option<BlockPos> {
    let height = site.height(heightmap, origin.x, origin.z);
    (height > site.volume.extent().min_y).then(|| BlockPos::new(origin.x, height, origin.z))
}

fn push_repeated(out: &mut Vec<BlockPos>, origin: BlockPos, count: i32) {
    out.extend(std::iter::repeat_n(origin, count.max(0) as usize));
}

fn push_fixed_in_chunk(origin: BlockPos, positions: &[[i32; 3]], out: &mut Vec<BlockPos>) {
    let chunk_x = origin.x >> 4;
    let chunk_z = origin.z >> 4;
    for &position in positions {
        let position = BlockPos::from(position);
        if position.x >> 4 == chunk_x && position.z >> 4 == chunk_z {
            out.push(position);
        }
    }
}

fn on_ground_y<W: WorldGenVolume, R>(
    site: &mut Site<'_, W, R>,
    x: i32,
    y_start: i32,
    z: i32,
    layer_to_place_on: i32,
) -> Option<i32> {
    let min_y = site.volume.extent().min_y;
    let mut current_layer = 0;
    let mut current = site.get(BlockPos::new(x, y_start, z));
    let mut y = y_start;
    while y > min_y {
        let below = site.get(BlockPos::new(x, y - 1, z));
        let world = site.states;
        let is_empty = |state: VoxelId| world.is_empty_or_water_or_lava(state);
        if !is_empty(below) && is_empty(current) && !world.bedrock.contains(below.0 as usize) {
            if current_layer == layer_to_place_on {
                return Some(y);
            }
            current_layer += 1;
        }
        current = below;
        y -= 1;
    }
    None
}
