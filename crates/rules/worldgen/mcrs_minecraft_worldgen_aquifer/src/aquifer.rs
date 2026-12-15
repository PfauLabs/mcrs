use crate::aquifer_cells::{AquiferCells, anchor};
use crate::aquifer_memory::AquiferMemory;
use crate::fluid_status::{AIR, FluidStatus, WAY_BELOW_MIN_Y, Window};
use glam::IVec3;
use mcrs_minecraft_chunk::VoxelId;
use mcrs_minecraft_noise::sample_grid::SampleGrid;
use mcrs_minecraft_numeric::{Divisor, remap, remap_clamped};
use mcrs_minecraft_worldgen_density::program::Workspace;
use mcrs_minecraft_worldgen_density_router::{AquiferConfig, NoiseTerrain};
use std::num::NonZeroU32;

const SPREAD_CELL_XZ: Divisor<NonZeroU32> = Divisor::positive(16).unwrap();
const FLUID_CELL_Y: Divisor<NonZeroU32> = Divisor::positive(40).unwrap();
const LAVA_CELL_XZ: Divisor<NonZeroU32> = Divisor::positive(64).unwrap();

const SURFACE_SAMPLING_OFFSETS_IN_CHUNKS: [[i32; 2]; 13] = [
    [0, 0],
    [-2, -1],
    [-1, -1],
    [0, -1],
    [1, -1],
    [-3, 0],
    [-2, 0],
    [-1, 0],
    [1, 0],
    [-2, 1],
    [-1, 1],
    [0, 1],
    [1, 1],
];

pub type Substance = Option<VoxelId>;

pub struct FluidField<'a> {
    terrain: &'a NoiseTerrain,
    config: Option<&'a AquiferConfig>,
    global: GlobalFluid,
    water: VoxelId,
    lava: VoxelId,
    ws: &'a mut Workspace,
    cells: &'a mut AquiferCells,
}

impl<'a> FluidField<'a> {
    pub fn new(
        terrain: &'a NoiseTerrain,
        levels: &mut AquiferMemory,
        cells: &'a mut AquiferCells,
        ws: &'a mut Workspace,
        min: IVec3,
        max: IVec3,
    ) -> Self {
        let router = &terrain.router;
        cells.open(terrain, levels, min, max);
        Self {
            terrain,
            config: terrain.aquifer.as_ref(),
            global: GlobalFluid::new(
                router.sea_level,
                router.default_fluid_state,
                router.lava_state(),
            ),
            water: router.water_state,
            lava: router.lava_state(),
            ws,
            cells,
        }
    }

    pub fn keep_memory(&self, levels: &mut AquiferMemory) {
        if levels.serves(&self.terrain.router) {
            self.cells.keep(levels);
        }
    }

    #[inline]
    fn cell_index(&self, grid: IVec3) -> usize {
        self.cells.index(grid)
    }

    fn surface_level(&mut self, x: i32, z: i32) -> i32 {
        let (quart_x, quart_z) = (x >> 2, z >> 2);
        let (Some(config), Some(slot)) = (self.config, self.cells.surface_slot(quart_x, quart_z))
        else {
            return 0;
        };
        if let Some(level) = self.cells.surface(slot) {
            return level;
        }
        let sampled = self.sample(
            config.surface_level,
            IVec3::new(quart_x << 2, 0, quart_z << 2),
        );
        let level = f64::from(sampled).floor() as i32;
        self.cells.put_surface(slot, level);
        level
    }

    #[inline]
    fn global_at(&self, y: i32) -> VoxelId {
        self.global.at(y).at(y)
    }

    fn sample(&mut self, root: usize, at: IVec3) -> f32 {
        let mut out = [0.0f32];
        self.terrain
            .router
            .fill_roots(self.ws, &SampleGrid::point(at), &[root], &mut out);
        let [value] = out;
        value
    }

    fn status(&mut self, index: usize) -> FluidStatus {
        if let Some(status) = self.cells.status(index) {
            return status;
        }
        let centre = self.cells.centre(index).unwrap_or_default();
        let status = self.compute_status(centre);
        self.cells.put(index, status);
        status
    }

    fn compute_status(&mut self, centre: IVec3) -> FluidStatus {
        let global = self.global.at(centre.y);
        let (top, bottom) = (centre.y + 12, centre.y - 12);
        let mut lowest = i32::MAX;
        let mut under_global_fluid = false;
        for (i, [ox, oz]) in SURFACE_SAMPLING_OFFSETS_IN_CHUNKS.iter().enumerate() {
            let (sx, sz) = (centre.x + (ox << 4), centre.z + (oz << 4));
            let surface = self.surface_level(sx, sz);
            let adjusted = surface + 8;
            let start = i == 0;
            if start && bottom > adjusted {
                return global;
            }
            let pokes_above = top > adjusted;
            if pokes_above || start {
                let at_surface = self.global.at(adjusted);
                if at_surface.at(adjusted) != AIR {
                    if start {
                        under_global_fluid = true;
                    }
                    if pokes_above {
                        return at_surface;
                    }
                }
            }
            lowest = lowest.min(surface);
        }
        let level = self.compute_level(centre, global, lowest, under_global_fluid);
        FluidStatus {
            level,
            fluid: self.compute_type(centre, global, level),
        }
    }

    fn compute_level(
        &mut self,
        centre: IVec3,
        global: FluidStatus,
        lowest_surface: i32,
        under_global_fluid: bool,
    ) -> i32 {
        let Some(config) = self.config else {
            return global.level;
        };
        let (exclusion, floodedness, spread) =
            (config.exclusion, config.floodedness, config.spread);
        let (partially, fully) = if f64::from(self.sample(exclusion, centre)) > 0.0 {
            (-1.0, -1.0)
        } else {
            let below_surface = f64::from(lowest_surface + 8 - centre.y);
            let factor = if under_global_fluid {
                remap_clamped(below_surface, 0.0, 64.0, 1.0, 0.0)
            } else {
                0.0
            };
            let noise = f64::from(self.sample(floodedness, centre)).clamp(-1.0, 1.0);
            let fully_threshold = remap(factor, 1.0, 0.0, -0.3, 0.8);
            let partially_threshold = remap(factor, 1.0, 0.0, -0.8, 0.4);
            (noise - partially_threshold, noise - fully_threshold)
        };
        if fully > 0.0 {
            global.level
        } else if partially > 0.0 {
            let (cell_x, cell_y, cell_z) = (
                SPREAD_CELL_XZ.floor_div(centre.x),
                FLUID_CELL_Y.floor_div(centre.y),
                SPREAD_CELL_XZ.floor_div(centre.z),
            );
            let noise = self.sample(spread, IVec3::new(cell_x, cell_y, cell_z));
            let spread = f64::from(noise * 10.0f32);
            let quantized = (spread / 3.0).floor() as i32 * 3;
            lowest_surface.min(cell_y * 40 + 20 + quantized)
        } else {
            WAY_BELOW_MIN_Y
        }
    }

    fn compute_type(&mut self, centre: IVec3, global: FluidStatus, level: i32) -> VoxelId {
        if level > -10 || level == WAY_BELOW_MIN_Y || global.fluid == self.lava {
            return global.fluid;
        }
        let Some(config) = self.config else {
            return global.fluid;
        };
        let root = config.lava;
        let at = IVec3::new(
            LAVA_CELL_XZ.floor_div(centre.x),
            FLUID_CELL_Y.floor_div(centre.y),
            LAVA_CELL_XZ.floor_div(centre.z),
        );
        let noise = self.sample(root, at);
        if f64::from(noise.abs()) > 0.3 {
            self.lava
        } else {
            global.fluid
        }
    }

    fn select(&self, x: i32, y: i32, z: i32) -> ([i32; 3], [usize; 3]) {
        let anchor = anchor(x, y, z);
        let mut distance = [i32::MAX; 3];
        let mut index = [0usize; 3];
        for dx in 0..=1 {
            for dy in -1..=1 {
                for dz in 0..=1 {
                    let cell = self.cell_index(anchor + IVec3::new(dx, dy, dz));
                    let Some(centre) = self.cells.centre(cell) else {
                        continue;
                    };
                    let d = centre - IVec3::new(x, y, z);
                    let new = d.x * d.x + d.y * d.y + d.z * d.z;
                    if distance[0] >= new {
                        index = [cell, index[0], index[1]];
                        distance = [new, distance[0], distance[1]];
                    } else if distance[1] >= new {
                        index = [index[0], cell, index[1]];
                        distance = [distance[0], new, distance[1]];
                    } else if distance[2] >= new {
                        index[2] = cell;
                        distance[2] = new;
                    }
                }
            }
        }
        (distance, index)
    }

    pub fn substance(
        &mut self,
        x: i32,
        y: i32,
        z: i32,
        density: f64,
        barrier: &mut impl FnMut(i32, i32, i32) -> f64,
    ) -> Substance {
        if density > 0.0 {
            return None;
        }
        let global = self.global.at(y);
        if self.config.is_none() {
            return Some(global.at(y));
        }
        if self.global_at(y) == self.lava {
            return Some(self.lava);
        }
        let (distance, index) = self.select(x, y, z);
        let status1 = self.status(index[0]);
        let similarity12 = similarity(distance[0], distance[1]);
        let fluid_state = status1.at(y);
        if similarity12 <= 0.0 {
            return Some(fluid_state);
        }
        if fluid_state == self.water && self.global_at(y - 1) == self.lava {
            return Some(fluid_state);
        }
        let mut noise = None;
        let status2 = self.status(index[1]);
        let barrier12 =
            similarity12 * self.pressure(x, y, z, &mut noise, status1, status2, barrier);
        if density + barrier12 > 0.0 {
            return None;
        }
        let status3 = self.status(index[2]);
        let similarity13 = similarity(distance[0], distance[2]);
        if similarity13 > 0.0 {
            let barrier13 = similarity12
                * similarity13
                * self.pressure(x, y, z, &mut noise, status1, status3, barrier);
            if density + barrier13 > 0.0 {
                return None;
            }
        }
        let similarity23 = similarity(distance[1], distance[2]);
        if similarity23 > 0.0 {
            let barrier23 = similarity12
                * similarity23
                * self.pressure(x, y, z, &mut noise, status2, status3, barrier);
            if density + barrier23 > 0.0 {
                return None;
            }
        }
        Some(fluid_state)
    }

    #[cfg_attr(
        mcrs_lint,
        expect(
            mcrs::too_many_arguments,
            reason = "independent inputs of one pressure computation"
        )
    )]
    fn pressure(
        &self,
        x: i32,
        y: i32,
        z: i32,
        noise: &mut Option<f64>,
        a: FluidStatus,
        b: FluidStatus,
        barrier: &mut impl FnMut(i32, i32, i32) -> f64,
    ) -> f64 {
        let (type_a, type_b) = (a.at(y), b.at(y));
        if (type_a == self.lava && type_b == self.water)
            || (type_a == self.water && type_b == self.lava)
        {
            return 2.0;
        }
        let level_diff = (a.level - b.level).abs();
        if level_diff == 0 {
            return 0.0;
        }
        let average = 0.5 * f64::from(a.level + b.level);
        let above_average = f64::from(y) + 0.5 - average;
        let towards_middle = f64::from(level_diff) / 2.0 - above_average.abs();
        let gradient = if above_average > 0.0 {
            towards_middle / if towards_middle > 0.0 { 1.5 } else { 2.5 }
        } else {
            let centre = 3.0 + towards_middle;
            centre / if centre > 0.0 { 3.0 } else { 10.0 }
        };
        let noise_value = if (-2.0..=2.0).contains(&gradient) {
            *noise.get_or_insert_with(|| barrier(x, y, z))
        } else {
            0.0
        };
        2.0 * (noise_value + gradient)
    }

    pub fn volume(&mut self, anchor: IVec3) -> Window {
        if self.config.is_none() {
            return Window::of(self.global.sea);
        }
        let slot = self.cells.volume_slot(anchor);
        if let Some(volume) = self.cells.volume(slot) {
            return volume;
        }
        let mut fold: Option<Window> = None;
        for dx in 0..=1 {
            for dy in -1..=1 {
                for dz in 0..=1 {
                    let index = self.cell_index(anchor + IVec3::new(dx, dy, dz));
                    let cell = Window::of(self.status(index));
                    fold = Some(fold.map_or(cell, |acc| acc.merge(cell)));
                }
            }
        }
        let Some(volume) = fold else {
            return Window::of(self.global.sea);
        };
        self.cells.put_volume(slot, volume);
        volume
    }

    pub fn substance_settled(
        &mut self,
        x: i32,
        y: i32,
        z: i32,
        density: f64,
        barrier: &mut impl FnMut(i32, i32, i32) -> f64,
    ) -> Substance {
        debug_assert!(density <= 0.0);
        let at = IVec3::new(x, y, z);
        match self.settle(at, at) {
            Some(status) => Some(status.at(y)),
            None => self.substance(x, y, z, density, barrier),
        }
    }

    fn margins(&self) -> Option<(i32, i32)> {
        let config = self.config?;
        Some((config.margin_above, config.margin_below))
    }

    pub fn settle(&mut self, min: IVec3, max: IVec3) -> Option<FluidStatus> {
        if max.y < self.global.lava_below {
            return Some(FluidStatus {
                level: max.y + 1,
                fluid: self.lava,
            });
        }
        if min.y < self.global.lava_below {
            return None;
        }
        let lo = anchor(min.x, min.y, min.z);
        let hi = anchor(max.x, max.y, max.z);
        let mut fold: Option<Window> = None;
        for gx in lo.x..=hi.x {
            for gy in lo.y..=hi.y {
                for gz in lo.z..=hi.z {
                    let volume = self.volume(IVec3::new(gx, gy, gz));
                    fold = Some(fold.map_or(volume, |acc| acc.merge(volume)));
                }
            }
        }
        let volume = fold?;
        if let Some(status) = volume.uniform() {
            return Some(status);
        }
        let (margin_above, margin_below) = self.margins()?;
        if min.y >= volume.lmax.saturating_add(margin_above) {
            return Some(FluidStatus {
                level: min.y,
                fluid: AIR,
            });
        }
        if let Some(fluid) = volume.one_type
            && max.y <= volume.lmin - margin_below
        {
            return Some(FluidStatus {
                level: max.y + 1,
                fluid,
            });
        }
        None
    }
}

pub fn point_barrier<'a>(
    terrain: &'a NoiseTerrain,
    ws: &'a mut Workspace,
) -> impl FnMut(i32, i32, i32) -> f64 + 'a {
    let root = terrain.aquifer.as_ref().map(|aquifer| aquifer.barrier);
    move |x, y, z| {
        let Some(root) = root else {
            return 0.0;
        };
        let mut out = [0.0f32];
        terrain.router.fill_roots(
            ws,
            &SampleGrid::point(IVec3::new(x, y, z)),
            &[root],
            &mut out,
        );
        let [value] = out;
        f64::from(value)
    }
}

#[inline]
fn similarity(distance1: i32, distance2: i32) -> f64 {
    1.0 - f64::from(distance2 - distance1) / 25.0
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct GlobalFluid {
    pub sea: FluidStatus,
    pub lava: FluidStatus,
    pub floor: i32,
    pub lava_below: i32,
}

impl GlobalFluid {
    pub fn new(sea_level: i32, default_fluid: VoxelId, lava: VoxelId) -> Self {
        let floor = sea_level.min(-54);
        Self {
            sea: FluidStatus {
                level: sea_level,
                fluid: default_fluid,
            },
            lava: FluidStatus {
                level: -54,
                fluid: lava,
            },
            floor,
            lava_below: if default_fluid == lava {
                sea_level
            } else {
                floor
            },
        }
    }

    #[inline]
    pub fn at(&self, y: i32) -> FluidStatus {
        if y < self.floor { self.lava } else { self.sea }
    }
}
