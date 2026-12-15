use glam::IVec3;
use mcrs_minecraft_block_predicate::block_state::BlockState;
use mcrs_minecraft_chunk::VoxelId;
use mcrs_minecraft_core::Direction;
use mcrs_minecraft_core::HeightmapName;
use mcrs_minecraft_numeric::remap_clamped;
use mcrs_minecraft_random::Random;
use mcrs_minecraft_random::worldgen::WorldgenRandom;
use mcrs_minecraft_trig::Sine;
use mcrs_minecraft_value_provider::{FloatProvider, IntProvider};
use mcrs_minecraft_worldgen_feature::compile::BlockResolver;
use mcrs_minecraft_worldgen_feature::placer::{Site, StateMask, WorldGenVolume, WorldStates};
use mcrs_minecraft_worldgen_feature::proto::SpeleothemPlacementMode;
use mcrs_voxel::BlockPos;

use mcrs_minecraft_worldgen_feature::column::scan_column;

fn speleothem_profile(
    xz_distance_from_center: f64,
    radius: f64,
    scale: f64,
    bluntness: f64,
) -> f64 {
    let distance = xz_distance_from_center.max(bluntness);
    let r = distance / radius * 0.384;
    let relative = scale
        * (0.75 * r.powf(1.333_333_333_333_333_3)
            - r.powf(0.666_666_666_666_666_6)
            - 0.333_333_333_333_333_3 * r.ln());
    relative.max(0.0) / 0.384 * radius
}

const THICKNESSES: usize = 5;
const TIP_MERGE: usize = 0;
pub(crate) const TIP: usize = 1;
pub(crate) const FRUSTUM: usize = 2;
const MIDDLE: usize = 3;
const BASE: usize = 4;

type PointedTable = [[[VoxelId; 2]; THICKNESSES]; 2];

#[derive(Clone, Debug)]
pub struct PointedStates {
    pub states: PointedTable,
    pub attached: Option<PointedTable>,
}

impl PointedStates {
    pub fn resolve(pointed: &BlockState, blocks: &impl BlockResolver) -> Option<Self> {
        Some(PointedStates {
            states: Self::table(pointed, blocks, None)?,
            attached: Self::table(pointed, blocks, Some("true")),
        })
    }

    fn table(
        pointed: &BlockState,
        blocks: &impl BlockResolver,
        attached: Option<&str>,
    ) -> Option<PointedTable> {
        const THICKNESS_NAMES: [&str; THICKNESSES] =
            ["tip_merge", "tip", "frustum", "middle", "base"];
        let mut states = [[[VoxelId(0); 2]; THICKNESSES]; 2];
        for (direction, name) in ["up", "down"].into_iter().enumerate() {
            for (thickness, thickness_name) in THICKNESS_NAMES.into_iter().enumerate() {
                for (waterlogged, flag) in ["false", "true"].into_iter().enumerate() {
                    let mut properties = std::collections::BTreeMap::new();
                    properties.insert("vertical_direction".to_owned(), name.to_owned());
                    properties.insert("thickness".to_owned(), thickness_name.to_owned());
                    properties.insert("waterlogged".to_owned(), flag.to_owned());
                    if let Some(attached) = attached {
                        properties.insert("attached".to_owned(), attached.to_owned());
                    }
                    let slot = states
                        .get_mut(direction)?
                        .get_mut(thickness)?
                        .get_mut(waterlogged)?;
                    *slot = blocks.state(&BlockState {
                        name: pointed.name.clone(),
                        properties: Some(properties),
                    })?;
                }
            }
        }
        Some(states)
    }

    fn get(
        &self,
        tip: TipDirection,
        thickness: usize,
        waterlogged: bool,
        attached: bool,
    ) -> VoxelId {
        let table = match (attached, &self.attached) {
            (true, Some(attached)) => attached,
            _ => &self.states,
        };
        table
            .get(tip.plane())
            .and_then(|plane| plane.get(thickness))
            .and_then(|pair| pair.get(usize::from(waterlogged)))
            .copied()
            .unwrap_or_default()
    }
}

#[derive(Clone, Debug)]
pub struct CompiledSpeleothemCluster {
    pub base_block: VoxelId,
    pub base_block_states: StateMask,
    pub pointed: PointedStates,
    pub pointed_block_states: StateMask,
    pub replaceable_blocks: StateMask,
    pub base_or_replaceable: StateMask,
    pub floor_to_ceiling_search_range: i32,
    pub height: IntProvider,
    pub radius: IntProvider,
    pub max_stalagmite_stalactite_height_diff: i32,
    pub height_deviation: i32,
    pub speleothem_block_layer_thickness: IntProvider,
    pub density: FloatProvider,
    pub wetness: FloatProvider,
    pub chance_of_speleothem_at_max_distance_from_center: f32,
    pub max_distance_from_edge_affecting_chance_of_speleothem: i32,
    pub max_distance_from_center_affecting_height_bias: i32,
    pub base_stone_overworld: StateMask,
    pub placement_mode: SpeleothemPlacementMode,
    pub set_attached: bool,
    pub allow_water_placement: bool,
}

impl CompiledSpeleothemCluster {
    fn can_place(&self, world: &WorldStates, state: VoxelId) -> bool {
        if self.allow_water_placement {
            world.is_empty_or_water(state)
        } else {
            world.air_states.contains(state.0 as usize)
        }
    }

    fn available<W: WorldGenVolume>(
        &self,
        site: &mut Site<'_, W>,
        start: BlockPos,
        step: i32,
        want: i32,
    ) -> i32 {
        let mut count = 0;
        while count < want
            && self.can_place(
                site.states,
                site.get(BlockPos::new(start.x, start.y + count * step, start.z)),
            )
        {
            count += 1;
        }
        count
    }
}

pub fn place_speleothem_cluster<W: WorldGenVolume>(
    config: &CompiledSpeleothemCluster,
    site: &mut Site<'_, W>,
    origin: BlockPos,
) -> bool {
    if !site.states.is_empty_or_water(site.get(origin)) {
        return false;
    }
    let cluster_height = config.height.sample(site.rng);
    let wetness = config.wetness.sample(site.rng);
    let density = config.density.sample(site.rng);
    let x_radius = config.radius.sample(site.rng);
    let z_radius = config.radius.sample(site.rng);

    for dx in -x_radius..=x_radius {
        for dz in -z_radius..=z_radius {
            let from_edge = (x_radius - dx.abs()).min(z_radius - dz.abs());
            let chance = f64::from(remap_clamped(
                from_edge as f32,
                0.0,
                config.max_distance_from_edge_affecting_chance_of_speleothem as f32,
                config.chance_of_speleothem_at_max_distance_from_center,
                1.0,
            ));
            let column = ClusterColumn {
                pos: origin + IVec3::new(dx, 0, dz),
                dx,
                dz,
                chance_of_water: wetness,
                chance_of_speleothem: chance,
                cluster_height,
                density,
            };
            place_cluster_column(config, site, &column);
        }
    }
    true
}

struct ClusterColumn {
    pos: BlockPos,
    dx: i32,
    dz: i32,
    chance_of_water: f32,
    chance_of_speleothem: f64,
    cluster_height: i32,
    density: f32,
}

fn place_cluster_column<W: WorldGenVolume>(
    config: &CompiledSpeleothemCluster,
    site: &mut Site<'_, W>,
    column: &ClusterColumn,
) {
    let ClusterColumn {
        pos,
        chance_of_water,
        cluster_height,
        ..
    } = *column;
    let world = site.states;
    let Some(scanned) = scan_column(
        site,
        pos,
        config.floor_to_ceiling_search_range,
        |state| config.can_place(world, state),
        |state| {
            !world.air_states.contains(state.0 as usize)
                && !world.water_states.contains(state.0 as usize)
        },
    ) else {
        return;
    };
    let both_ends = config.placement_mode == SpeleothemPlacementMode::FloorAndCeiling;
    let scanned_floor = scanned
        .floor
        .filter(|_| config.placement_mode != SpeleothemPlacementMode::CeilingOnly);
    let ceiling = scanned
        .ceiling
        .filter(|_| config.placement_mode != SpeleothemPlacementMode::FloorOnly);
    if ceiling.is_none() && scanned_floor.is_none() {
        return;
    }
    let max_height = match scanned.height() {
        Some(height) if !both_ends => cluster_height.min(height),
        _ => cluster_height,
    };

    let want_pool = site.rng.next_f32() < chance_of_water;
    let floor = match scanned_floor {
        Some(floor)
            if want_pool && can_place_pool(config, site, BlockPos::new(pos.x, floor, pos.z)) =>
        {
            site.set(BlockPos::new(pos.x, floor, pos.z), site.states.water);
            Some(floor - 1)
        }
        other => other,
    };

    let stalactite_max = match (ceiling, floor) {
        (Some(ceiling), Some(floor)) if both_ends => cluster_height.min(ceiling - floor),
        _ => max_height,
    };
    let stalactite_height = stalactite_height(config, site, column, ceiling, stalactite_max);
    let stalagmite_height = stalagmite_height(
        config,
        site,
        column,
        [ceiling, floor],
        stalactite_height,
        max_height,
    );

    let (stalactite_height, stalagmite_height) = match (ceiling, floor) {
        (Some(ceiling), Some(floor))
            if ceiling - stalactite_height <= floor + stalagmite_height =>
        {
            let lowest = (ceiling - stalactite_height).max(floor + 1);
            let highest = (floor + stalagmite_height).min(ceiling - 1);
            let bottom = site.rng.next_int_between_inclusive(lowest, highest + 1);
            (ceiling - bottom, bottom - 1 - floor)
        }
        _ => (stalactite_height, stalagmite_height),
    };
    let stalactite_height = ceiling.map_or(stalactite_height, |ceiling| {
        config.available(
            site,
            BlockPos::new(pos.x, ceiling - 1, pos.z),
            -1,
            stalactite_height,
        )
    });
    let stalagmite_height = floor.map_or(stalagmite_height, |floor| {
        config.available(
            site,
            BlockPos::new(pos.x, floor + 1, pos.z),
            1,
            stalagmite_height,
        )
    });

    grow_column(
        config,
        site,
        pos,
        [ceiling, floor],
        [stalactite_height, stalagmite_height],
    );
}

fn stalactite_height<W: WorldGenVolume>(
    config: &CompiledSpeleothemCluster,
    site: &mut Site<'_, W>,
    column: &ClusterColumn,
    ceiling: Option<i32>,
    max_height: i32,
) -> i32 {
    let ClusterColumn {
        pos,
        dx,
        dz,
        chance_of_speleothem,
        density,
        ..
    } = *column;
    let want_stalactite = site.rng.next_f64() < chance_of_speleothem;
    match ceiling {
        Some(ceiling)
            if want_stalactite
                && !site.holds(
                    &site.states.lava_states,
                    BlockPos::new(pos.x, ceiling, pos.z),
                ) =>
        {
            let thickness = config.speleothem_block_layer_thickness.sample(site.rng);
            replace_with_base(
                config,
                site,
                BlockPos::new(pos.x, ceiling, pos.z),
                thickness,
                1,
            );
            cluster_speleothem_height(config, site.rng, dx, dz, density, max_height)
        }
        _ => 0,
    }
}

fn stalagmite_height<W: WorldGenVolume>(
    config: &CompiledSpeleothemCluster,
    site: &mut Site<'_, W>,
    column: &ClusterColumn,
    [ceiling, floor]: [Option<i32>; 2],
    stalactite_height: i32,
    max_height: i32,
) -> i32 {
    let ClusterColumn {
        pos,
        dx,
        dz,
        chance_of_speleothem,
        density,
        ..
    } = *column;
    let want_stalagmite = site.rng.next_f64() < chance_of_speleothem;
    match floor {
        Some(floor)
            if want_stalagmite
                && !site.holds(&site.states.lava_states, BlockPos::new(pos.x, floor, pos.z)) =>
        {
            let thickness = config.speleothem_block_layer_thickness.sample(site.rng);
            replace_with_base(
                config,
                site,
                BlockPos::new(pos.x, floor, pos.z),
                thickness,
                -1,
            );
            if ceiling.is_some() {
                let diff = config.max_stalagmite_stalactite_height_diff;
                (stalactite_height + site.rng.next_int_between_inclusive(-diff, diff)).max(0)
            } else {
                cluster_speleothem_height(config, site.rng, dx, dz, density, max_height)
            }
        }
        _ => 0,
    }
}

fn grow_column<W: WorldGenVolume>(
    config: &CompiledSpeleothemCluster,
    site: &mut Site<'_, W>,
    pos: BlockPos,
    [ceiling, floor]: [Option<i32>; 2],
    [stalactite_height, stalagmite_height]: [i32; 2],
) {
    let merges = site.rng.next_bool()
        && stalactite_height > 0
        && stalagmite_height > 0
        && matches!((ceiling, floor), (Some(ceiling), Some(floor))
            if stalactite_height + stalagmite_height == ceiling - floor - 1);
    let merge_tips = if merges { TipEnd::Merged } else { TipEnd::Open };

    let grow = Growth {
        pointed: &config.pointed,
        root: &config.base_or_replaceable,
        set_attached: config.set_attached,
    };
    if let Some(ceiling) = ceiling {
        grow.grow(
            site,
            BlockPos::new(pos.x, ceiling - 1, pos.z),
            TipDirection::Down,
            stalactite_height,
            merge_tips,
        );
    }
    if let Some(floor) = floor {
        grow.grow(
            site,
            BlockPos::new(pos.x, floor + 1, pos.z),
            TipDirection::Up,
            stalagmite_height,
            merge_tips,
        );
    }
}

fn cluster_speleothem_height(
    config: &CompiledSpeleothemCluster,
    rng: &mut WorldgenRandom,
    dx: i32,
    dz: i32,
    density: f32,
    max_height: i32,
) -> i32 {
    if rng.next_f32() > density {
        return 0;
    }
    let from_center = dx.abs() + dz.abs();
    let mean = remap_clamped(
        f64::from(from_center),
        0.0,
        f64::from(config.max_distance_from_center_affecting_height_bias),
        f64::from(max_height) / 2.0,
        0.0,
    ) as f32;
    (mean + rng.next_gaussian() as f32 * config.height_deviation as f32)
        .clamp(0.0, max_height as f32) as i32
}

fn can_place_pool<W: WorldGenVolume>(
    config: &CompiledSpeleothemCluster,
    site: &mut Site<'_, W>,
    pos: BlockPos,
) -> bool {
    let state = site.get(pos).0 as usize;
    if site.states.water_states.contains(state)
        || config.base_block_states.contains(state)
        || config.pointed_block_states.contains(state)
    {
        return false;
    }
    if site.holds(&site.states.water_fluid, pos + IVec3::Y) {
        return false;
    }
    let mut adjacent = |at: BlockPos| {
        site.holds(&config.base_stone_overworld, at) || site.holds(&site.states.water_fluid, at)
    };
    Direction::HORIZONTAL
        .iter()
        .all(|side| adjacent(pos + side.normal()))
        && adjacent(pos + IVec3::NEG_Y)
}

fn replace_with_base<W: WorldGenVolume>(
    config: &CompiledSpeleothemCluster,
    site: &mut Site<'_, W>,
    first: BlockPos,
    max_count: i32,
    direction: i32,
) {
    let mut pos = first;
    for _ in 0..max_count {
        if !site.holds(&config.replaceable_blocks, pos) {
            return;
        }
        site.set(pos, config.base_block);
        pos.y += direction;
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum TipDirection {
    Down,
    Up,
}

impl TipDirection {
    pub(crate) const fn step(self) -> i32 {
        match self {
            TipDirection::Down => -1,
            TipDirection::Up => 1,
        }
    }

    const fn plane(self) -> usize {
        match self {
            TipDirection::Up => 0,
            TipDirection::Down => 1,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum TipEnd {
    Open,
    Merged,
}

pub(crate) struct Growth<'a> {
    pub pointed: &'a PointedStates,
    pub root: &'a StateMask,
    pub set_attached: bool,
}

impl Growth<'_> {
    pub(crate) fn grow<W: WorldGenVolume>(
        &self,
        site: &mut Site<'_, W>,
        start: BlockPos,
        tip: TipDirection,
        height: i32,
        tip_end: TipEnd,
    ) {
        let step = tip.step();
        if height <= 0 || !site.holds(self.root, start - IVec3::Y * step) {
            return;
        }
        let mut pos = start;
        for remaining in (1..=height).rev() {
            let thickness = match remaining {
                2 => FRUSTUM,
                1 if tip_end == TipEnd::Merged => TIP_MERGE,
                1 => TIP,
                _ if remaining == height => BASE,
                _ => MIDDLE,
            };
            let current = site.get(pos);
            let waterlogged = site.states.water_fluid.contains(current.0 as usize);
            let attached = self.set_attached && remaining == height;
            site.set(pos, self.pointed.get(tip, thickness, waterlogged, attached));
            pos.y += step;
        }
    }
}

#[derive(Clone, Debug)]
pub struct CompiledLargeSpeleothem {
    pub base: VoxelId,
    pub column_edge: StateMask,
    pub floor_to_ceiling_search_range: i32,
    pub column_radius_min: i32,
    pub column_radius_max: i32,
    pub height_scale: FloatProvider,
    pub max_column_radius_to_cave_height_ratio: f32,
    pub stalactite_bluntness: FloatProvider,
    pub stalagmite_bluntness: FloatProvider,
    pub wind_speed: FloatProvider,
    pub min_radius_for_wind: i32,
    pub min_bluntness_for_wind: f32,
    pub base_stone_overworld: StateMask,
}

#[derive(Clone, Copy, Debug)]
struct Wind {
    origin_y: i32,
    speed: (f64, f64),
    max_offset: i32,
}

impl Wind {
    fn offset(&self, pos: BlockPos) -> BlockPos {
        let (x, z) = self.speed;
        let scale = f64::from(self.origin_y - pos.y);
        let clamp = |value: f64| {
            (value * scale)
                .floor()
                .clamp(f64::from(-self.max_offset), f64::from(self.max_offset)) as i32
        };
        BlockPos::new(pos.x + clamp(x), pos.y, pos.z + clamp(z))
    }
}

#[derive(Clone, Copy, Debug)]
struct Shape {
    root: BlockPos,
    pointing_up: bool,
    radius: i32,
    bluntness: f64,
    scale: f64,
}

impl Shape {
    fn height_at_radius(&self, check_radius: f32) -> i32 {
        speleothem_profile(
            f64::from(check_radius),
            f64::from(self.radius),
            self.scale,
            self.bluntness,
        ) as i32
    }

    fn suitable_for_wind(&self, min_radius: i32, min_bluntness: f32) -> bool {
        self.radius >= min_radius && self.bluntness >= f64::from(min_bluntness)
    }
}
pub fn place_large_speleothem<W: WorldGenVolume>(
    config: &CompiledLargeSpeleothem,
    site: &mut Site<'_, W>,
    origin: BlockPos,
) -> bool {
    if !site.states.is_empty_or_water(site.get(origin)) {
        return false;
    }
    let world = site.states;
    let Some(column) = scan_column(
        site,
        origin,
        config.floor_to_ceiling_search_range,
        |state| world.is_empty_or_water(state),
        |state| config.column_edge.contains(state.0 as usize),
    ) else {
        return false;
    };
    let (Some(floor), Some(ceiling)) = (column.floor, column.ceiling) else {
        return false;
    };
    let height = ceiling - floor - 1;
    if height < 4 {
        return false;
    }

    let by_cave_height = (height as f32 * config.max_column_radius_to_cave_height_ratio) as i32;
    let max_radius = by_cave_height.clamp(config.column_radius_min, config.column_radius_max);
    let radius = site
        .rng
        .next_int_between_inclusive(config.column_radius_min, max_radius);

    let mut stalactite = Shape {
        root: BlockPos::new(origin.x, ceiling - 1, origin.z),
        pointing_up: false,
        radius,
        bluntness: f64::from(config.stalactite_bluntness.sample(site.rng)),
        scale: f64::from(config.height_scale.sample(site.rng)),
    };
    let mut stalagmite = Shape {
        root: BlockPos::new(origin.x, floor + 1, origin.z),
        pointing_up: true,
        radius,
        bluntness: f64::from(config.stalagmite_bluntness.sample(site.rng)),
        scale: f64::from(config.height_scale.sample(site.rng)),
    };

    let wind = (stalactite
        .suitable_for_wind(config.min_radius_for_wind, config.min_bluntness_for_wind)
        && stalagmite.suitable_for_wind(config.min_radius_for_wind, config.min_bluntness_for_wind))
    .then(|| {
        let speed = config.wind_speed.sample(site.rng);
        let direction = site.rng.next_f32() * std::f32::consts::PI;
        Wind {
            origin_y: origin.y,
            speed: (
                f64::from(Sine::Truncated.cos(f64::from(direction)) * speed),
                f64::from(Sine::Truncated.sin(f64::from(direction)) * speed),
            ),
            max_offset: 16 - radius,
        }
    });

    let stalactite_rooted = embed_base(&mut stalactite, site, wind);
    let stalagmite_rooted = embed_base(&mut stalagmite, site, wind);
    if stalactite_rooted {
        place_shape(config, &stalactite, site, wind);
    }
    if stalagmite_rooted {
        place_shape(config, &stalagmite, site, wind);
    }
    true
}
fn embed_base<W: WorldGenVolume>(
    shape: &mut Shape,
    site: &mut Site<'_, W>,
    wind: Option<Wind>,
) -> bool {
    while shape.radius > 1 {
        let mut root = shape.root;
        let tries = 10.min(shape.height_at_radius(0.0));
        for _ in 0..tries {
            if site.holds(&site.states.lava_states, root) {
                return false;
            }
            if circle_mostly_embedded(site, wind.map_or(root, |w| w.offset(root)), shape.radius) {
                shape.root = root;
                return true;
            }
            root.y += if shape.pointing_up { -1 } else { 1 };
        }
        shape.radius /= 2;
    }
    false
}

fn circle_mostly_embedded<W: WorldGenVolume>(
    site: &mut Site<'_, W>,
    center: BlockPos,
    xz_radius: i32,
) -> bool {
    if site.states.is_empty_or_water_or_lava(site.get(center)) {
        return false;
    }
    let increment = 6.0f32 / xz_radius as f32;
    let mut angle = 0.0f32;
    while angle < std::f32::consts::TAU {
        let dx = (Sine::Truncated.cos(f64::from(angle)) * xz_radius as f32) as i32;
        let dz = (Sine::Truncated.sin(f64::from(angle)) * xz_radius as f32) as i32;
        let at = center + IVec3::new(dx, 0, dz);
        if site.states.is_empty_or_water_or_lava(site.get(at)) {
            return false;
        }
        angle += increment;
    }
    true
}

fn place_shape<W: WorldGenVolume>(
    config: &CompiledLargeSpeleothem,
    shape: &Shape,
    site: &mut Site<'_, W>,
    wind: Option<Wind>,
) {
    let step = if shape.pointing_up { 1 } else { -1 };
    for dx in -shape.radius..=shape.radius {
        for dz in -shape.radius..=shape.radius {
            let current_radius = ((dx * dx + dz * dz) as f32).sqrt();
            if current_radius > shape.radius as f32 {
                continue;
            }
            let mut height = shape.height_at_radius(current_radius);
            if height <= 0 {
                continue;
            }
            if site.rng.next_f32() < 0.2 {
                height = (height as f32 * (site.rng.next_f32() * (1.0f32 - 0.8) + 0.8)) as i32;
            }
            let mut pos = shape.root + IVec3::new(dx, 0, dz);
            let max_y = if shape.pointing_up {
                site.height(HeightmapName::WorldSurfaceWg, pos.x, pos.z)
            } else {
                i32::MAX
            };
            let mut out_of_stone = false;
            for _ in 0..height {
                if pos.y >= max_y {
                    break;
                }
                let at = wind.map_or(pos, |w| w.offset(pos));
                if site.states.is_empty_or_water_or_lava(site.get(at)) {
                    out_of_stone = true;
                    site.set(at, config.base);
                } else if out_of_stone && site.holds(&config.base_stone_overworld, at) {
                    break;
                }
                pos.y += step;
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use mcrs_minecraft_worldgen_feature::column::Column;
    use mcrs_minecraft_worldgen_feature::placer::{DeniedAccesses, mask_of};

    use mcrs_minecraft_value_provider::DispatchedFloatProvider;

    use super::*;
    use mcrs_minecraft_worldgen_feature::placer::BoxRegion;

    const STONE: VoxelId = VoxelId(1);
    const DRIPSTONE: VoxelId = VoxelId(2);
    const WATER: VoxelId = VoxelId(3);
    const LAVA: VoxelId = VoxelId(4);
    const POINTED: u16 = 100;

    pub(crate) fn pointed_states(first: u16) -> PointedStates {
        let mut states = [[[VoxelId(0); 2]; THICKNESSES]; 2];
        for (direction, plane) in states.iter_mut().enumerate() {
            for (thickness, pair) in plane.iter_mut().enumerate() {
                for (waterlogged, slot) in pair.iter_mut().enumerate() {
                    *slot = VoxelId(first + (direction * 10 + thickness * 2 + waterlogged) as u16);
                }
            }
        }
        PointedStates {
            states,
            attached: None,
        }
    }

    fn cluster() -> CompiledSpeleothemCluster {
        CompiledSpeleothemCluster {
            base_block: DRIPSTONE,
            base_block_states: mask_of([DRIPSTONE]),
            pointed: pointed_states(POINTED),
            pointed_block_states: StateMask::default(),
            replaceable_blocks: mask_of([STONE, DRIPSTONE]),
            base_or_replaceable: mask_of([STONE, DRIPSTONE]),
            floor_to_ceiling_search_range: 12,
            height: IntProvider::Constant(4),
            radius: IntProvider::Constant(1),
            max_stalagmite_stalactite_height_diff: 1,
            height_deviation: 3,
            speleothem_block_layer_thickness: IntProvider::Constant(2),
            density: FloatProvider::Constant(1.0),
            wetness: FloatProvider::Constant(0.0),
            chance_of_speleothem_at_max_distance_from_center: 0.1,
            max_distance_from_edge_affecting_chance_of_speleothem: 3,
            max_distance_from_center_affecting_height_bias: 8,
            base_stone_overworld: mask_of([STONE]),
            placement_mode: SpeleothemPlacementMode::FloorAndCeiling,
            set_attached: false,
            allow_water_placement: true,
        }
    }

    fn cave(floor: i32, ceiling: i32) -> BoxRegion {
        let mut volume = BoxRegion::arena();
        volume.world.water = WATER;
        volume.world.water_states = mask_of([WATER]);
        volume.world.water_fluid = mask_of([WATER]);
        volume.world.water_source = mask_of([WATER]);
        volume.world.lava_states = mask_of([LAVA]);
        for x in -8..=8 {
            for z in -8..=8 {
                for y in floor - 8..=ceiling + 8 {
                    if y <= floor || y >= ceiling {
                        volume.seed(BlockPos::new(x, y, z), STONE);
                    }
                }
                volume.set_height(x, z, 1000);
            }
        }
        volume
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

    #[test]
    fn a_column_scan_finds_both_edges() {
        let mut volume = cave(10, 20);
        let world = volume.world.clone();
        let column = on_site(&mut volume, &mut WorldgenRandom::new(0), |site| {
            scan_column(
                site,
                BlockPos::new(0, 15, 0),
                12,
                |state| world.is_empty_or_water(state),
                |state| !world.is_empty_or_water(state),
            )
        })
        .expect("the origin is inside the column");
        assert_eq!(
            column,
            Column {
                floor: Some(10),
                ceiling: Some(20)
            }
        );
        assert_eq!(column.height(), Some(9));
    }

    #[test]
    fn a_scan_started_in_stone_finds_no_column() {
        let mut volume = cave(10, 20);
        let world = volume.world.clone();
        assert!(
            on_site(
                &mut volume,
                &mut WorldgenRandom::new(0),
                |site| scan_column(
                    site,
                    BlockPos::new(0, 5, 0),
                    12,
                    |state| world.is_empty_or_water(state),
                    |state| !world.is_empty_or_water(state),
                )
            )
            .is_none()
        );
    }

    #[test]
    fn a_cluster_outside_a_cave_places_nothing_and_draws_nothing() {
        let mut volume = cave(10, 20);
        let mut rng = WorldgenRandom::new(5);
        let before = rng.clone();
        assert!(!on_site(&mut volume, &mut rng, |site| {
            place_speleothem_cluster(&cluster(), site, BlockPos::new(0, 5, 0))
        }));
        assert_eq!(rng, before);
    }

    #[test]
    fn cluster_draw_count_anchor() {
        let mut volume = cave(10, 20);
        let mut rng = WorldgenRandom::new(0x005e_ed77);
        assert!(on_site(&mut volume, &mut rng, |site| {
            place_speleothem_cluster(&cluster(), site, BlockPos::new(0, 15, 0))
        }));
        let grown = volume
            .written()
            .iter()
            .filter(|(_, state)| state.0 >= POINTED)
            .count();
        assert!(grown > 0, "a full-density cluster grows something");
        assert!(
            volume
                .written()
                .iter()
                .any(|(_, state)| *state == DRIPSTONE),
            "the layer under each end is replaced with the base block"
        );
        assert_eq!(rng.next_java_long(), CLUSTER_PIN);
    }

    const CLUSTER_PIN: i64 = 3120301191049866738;

    #[test]
    fn a_ceiling_only_cluster_hangs_attached_columns_and_grows_nothing_up() {
        const ATTACHED: u16 = 100;
        let mut config = cluster();
        let mut pointed = pointed_states(POINTED);
        pointed.attached = Some(pointed_states(POINTED + ATTACHED).states);
        config.pointed = pointed;
        config.placement_mode = SpeleothemPlacementMode::CeilingOnly;
        config.set_attached = true;
        config.allow_water_placement = false;
        config.chance_of_speleothem_at_max_distance_from_center = 1.0;
        let mut volume = cave(10, 20);
        assert!(on_site(
            &mut volume,
            &mut WorldgenRandom::new(0x005e_ed77),
            |site| { place_speleothem_cluster(&config, site, BlockPos::new(0, 15, 0)) }
        ));

        let written = volume.written();
        let grown: Vec<_> = written
            .iter()
            .filter(|(_, state)| state.0 >= POINTED)
            .collect();
        assert!(!grown.is_empty());
        for ((_, y, _), state) in grown {
            let index = (state.0 - POINTED) % ATTACHED;
            assert!(index >= 10, "only downward states: {state:?} at y {y}");
            assert_eq!(state.0 >= POINTED + ATTACHED, *y == 19, "attached at y {y}");
        }
    }

    fn dripstone() -> CompiledLargeSpeleothem {
        CompiledLargeSpeleothem {
            base: DRIPSTONE,
            column_edge: mask_of([STONE, LAVA, DRIPSTONE]),
            floor_to_ceiling_search_range: 30,
            column_radius_min: 3,
            column_radius_max: 16,
            height_scale: FloatProvider::Dispatched(DispatchedFloatProvider::Uniform {
                min_inclusive: 0.4,
                max_exclusive: 2.0,
            }),
            max_column_radius_to_cave_height_ratio: 0.33,
            stalactite_bluntness: FloatProvider::Dispatched(DispatchedFloatProvider::Uniform {
                min_inclusive: 0.3,
                max_exclusive: 0.9,
            }),
            stalagmite_bluntness: FloatProvider::Dispatched(DispatchedFloatProvider::Uniform {
                min_inclusive: 0.4,
                max_exclusive: 1.0,
            }),
            wind_speed: FloatProvider::Dispatched(DispatchedFloatProvider::Uniform {
                min_inclusive: 0.0,
                max_exclusive: 0.3,
            }),
            min_radius_for_wind: 4,
            min_bluntness_for_wind: 0.6,
            base_stone_overworld: mask_of([STONE]),
        }
    }

    #[test]
    fn a_cave_shorter_than_four_is_refused_before_any_draw() {
        let mut volume = cave(10, 13);
        let mut rng = WorldgenRandom::new(3);
        let before = rng.clone();
        assert!(!on_site(&mut volume, &mut rng, |site| {
            place_large_speleothem(&dripstone(), site, BlockPos::new(0, 11, 0))
        }));
        assert_eq!(rng, before, "the height gate precedes the radius draw");
    }

    #[test]
    fn a_tall_cave_takes_a_large_dripstone_column() {
        let mut volume = cave(0, 40);
        assert!(on_site(
            &mut volume,
            &mut WorldgenRandom::new(0x1234_5678),
            |site| { place_large_speleothem(&dripstone(), site, BlockPos::new(0, 20, 0)) }
        ));
        assert!(
            volume
                .written()
                .iter()
                .any(|(_, state)| *state == DRIPSTONE)
        );
    }
}
