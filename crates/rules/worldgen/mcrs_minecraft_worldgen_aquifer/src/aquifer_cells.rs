use crate::aquifer_memory::AquiferMemory;
use crate::fluid_status::{FluidStatus, Window};
use glam::IVec3;
use mcrs_minecraft_numeric::Divisor;
use mcrs_minecraft_random::{Random, RandomSource};
use mcrs_minecraft_worldgen_density_router::NoiseTerrain;
use mcrs_minecraft_worldgen_density_router::RouterKey;
use std::num::NonZeroU32;

const X_SPACING_SHIFT: i32 = 4;
const Y_SPACING: i32 = 12;
const Y_CELLS: Divisor<NonZeroU32> = Divisor::positive(Y_SPACING).unwrap();
const SAMPLE_OFFSET_X: i32 = -5;
const SAMPLE_OFFSET_Y: i32 = 1;
const SAMPLE_OFFSET_Z: i32 = -5;

#[derive(Default, Debug)]
pub struct AquiferCells {
    owner: Option<RouterKey>,
    min_grid: IVec3,
    max_grid: IVec3,
    size: IVec3,
    centres: Vec<IVec3>,
    statuses: Vec<Option<FluidStatus>>,
    window_min: IVec3,
    window_size: IVec3,
    surface_min_quart: (i32, i32),
    surface_quarts_x: i32,
    surface: Vec<Option<i32>>,
    volumes: Vec<Option<Window>>,
}

impl AquiferCells {
    pub fn cover(&mut self, terrain: &NoiseTerrain, min: IVec3, max: IVec3) {
        let Some(config) = terrain.aquifer.as_ref() else {
            return;
        };
        let min_grid = anchor(min.x, min.y, min.z) - IVec3::Y;
        let max_grid = anchor(max.x, max.y, max.z) + IVec3::ONE;
        let owner = terrain.router.key();
        if self.owner == Some(owner)
            && self.min_grid.cmple(min_grid).all()
            && self.max_grid.cmpge(max_grid).all()
        {
            return;
        }
        self.owner = Some(owner);
        self.min_grid = min_grid;
        self.max_grid = max_grid;
        self.size = max_grid - min_grid + IVec3::ONE;
        self.centres.clear();
        for gy in min_grid.y..=max_grid.y {
            for gz in min_grid.z..=max_grid.z {
                for gx in min_grid.x..=max_grid.x {
                    self.centres.push(centre(&config.random, gx, gy, gz));
                }
            }
        }
        self.statuses.clear();
        self.statuses.resize(self.centres.len(), None);
    }

    #[inline]
    pub(crate) fn index(&self, grid: IVec3) -> usize {
        flat(grid - self.min_grid, self.size)
    }

    pub(crate) fn open(
        &mut self,
        terrain: &NoiseTerrain,
        levels: &mut AquiferMemory,
        min: IVec3,
        max: IVec3,
    ) {
        self.window_min = IVec3::ZERO;
        self.window_size = IVec3::ZERO;
        self.surface_min_quart = (0, 0);
        self.surface_quarts_x = 0;
        self.surface.clear();
        self.volumes.clear();
        if terrain.aquifer.is_none() {
            return;
        }

        let min_grid = anchor(min.x, min.y, min.z) - IVec3::Y;
        let max_grid = anchor(max.x, max.y, max.z) + IVec3::ONE;
        let grid_size = max_grid - min_grid + IVec3::ONE;
        self.window_min = min_grid;
        self.window_size = grid_size;

        self.cover(terrain, min, max);

        let quart_min = (
            ((min_grid.x << X_SPACING_SHIFT) - 48) >> 2,
            ((min_grid.z << X_SPACING_SHIFT) - 16) >> 2,
        );
        let quart_max = (
            ((max_grid.x << X_SPACING_SHIFT) + 25) >> 2,
            ((max_grid.z << X_SPACING_SHIFT) + 25) >> 2,
        );
        levels.retarget(&terrain.router);
        self.recall(levels, min_grid, max_grid);
        for quart_z in quart_min.1..=quart_max.1 {
            for quart_x in quart_min.0..=quart_max.0 {
                self.surface.push(levels.get(quart_x, quart_z));
            }
        }
        self.surface_min_quart = quart_min;
        self.surface_quarts_x = quart_max.0 - quart_min.0 + 1;

        let volumes = ((grid_size.x - 1) * (grid_size.y - 2) * (grid_size.z - 1)) as usize;
        self.volumes.resize(volumes, None);
    }

    fn recall(&mut self, levels: &AquiferMemory, min_grid: IVec3, max_grid: IVec3) {
        for cell in cells_between(min_grid, max_grid) {
            let index = self.index(cell);
            if self.status(index).is_none()
                && let Some(status) = levels.status(cell)
            {
                self.put(index, status);
            }
        }
    }

    pub(crate) fn keep(&self, levels: &mut AquiferMemory) {
        let max_grid = self.window_min + self.window_size - IVec3::ONE;
        for cell in cells_between(self.window_min, max_grid) {
            if let Some(status) = self.status(self.index(cell)) {
                levels.put_status(cell, status);
            }
        }
        let (min_x, min_z) = self.surface_min_quart;
        let rows = self.surface.chunks(self.surface_quarts_x.max(1) as usize);
        for (row, quart_z) in rows.zip(min_z..) {
            for (known, quart_x) in row.iter().zip(min_x..) {
                if let Some(level) = known {
                    levels.put(quart_x, quart_z, *level);
                }
            }
        }
    }

    pub(crate) fn surface_slot(&self, quart_x: i32, quart_z: i32) -> Option<usize> {
        let (qx, qz) = (
            quart_x - self.surface_min_quart.0,
            quart_z - self.surface_min_quart.1,
        );
        debug_assert!(
            qx >= 0 && qx < self.surface_quarts_x && qz >= 0,
            "the surface quart ({quart_x}, {quart_z}) lies outside the window the field opened"
        );
        let slot = (qz * self.surface_quarts_x + qx) as usize;
        (slot < self.surface.len()).then_some(slot)
    }

    #[inline]
    pub(crate) fn surface(&self, slot: usize) -> Option<i32> {
        self.surface.get(slot).copied().flatten()
    }

    pub(crate) fn put_surface(&mut self, slot: usize, level: i32) {
        if let Some(known) = self.surface.get_mut(slot) {
            *known = Some(level);
        }
    }

    #[inline]
    pub(crate) fn volume_slot(&self, anchor: IVec3) -> usize {
        flat(
            anchor - self.window_min - IVec3::Y,
            self.window_size - IVec3::new(1, 2, 1),
        )
    }

    #[inline]
    pub(crate) fn volume(&self, slot: usize) -> Option<Window> {
        self.volumes.get(slot).copied().flatten()
    }

    pub(crate) fn put_volume(&mut self, slot: usize, volume: Window) {
        if let Some(known) = self.volumes.get_mut(slot) {
            *known = Some(volume);
        }
    }

    #[inline]
    pub(crate) fn centre(&self, index: usize) -> Option<IVec3> {
        self.centres.get(index).copied()
    }

    #[inline]
    pub(crate) fn status(&self, index: usize) -> Option<FluidStatus> {
        self.statuses.get(index).copied().flatten()
    }

    pub(crate) fn put(&mut self, index: usize, status: FluidStatus) {
        if let Some(slot) = self.statuses.get_mut(index) {
            *slot = Some(status);
        }
    }
}

fn centre(random: &RandomSource, gx: i32, gy: i32, gz: i32) -> IVec3 {
    let mut random = random.clone().fork_at(IVec3::new(gx, gy, gz));
    let jx = random.next_i32_bound(10);
    let jy = random.next_i32_bound(9);
    let jz = random.next_i32_bound(10);
    IVec3::new(
        (gx << X_SPACING_SHIFT) + jx,
        gy * Y_SPACING + jy,
        (gz << X_SPACING_SHIFT) + jz,
    )
}

fn cells_between(min: IVec3, max: IVec3) -> impl Iterator<Item = IVec3> {
    (min.y..=max.y).flat_map(move |y| {
        (min.z..=max.z).flat_map(move |z| (min.x..=max.x).map(move |x| IVec3::new(x, y, z)))
    })
}

#[inline]
pub(crate) fn anchor(x: i32, y: i32, z: i32) -> IVec3 {
    IVec3::new(
        (x + SAMPLE_OFFSET_X) >> X_SPACING_SHIFT,
        Y_CELLS.floor_div(y + SAMPLE_OFFSET_Y),
        (z + SAMPLE_OFFSET_Z) >> X_SPACING_SHIFT,
    )
}

#[inline]
fn flat(at: IVec3, size: IVec3) -> usize {
    debug_assert!(
        at.cmpge(IVec3::ZERO).all() && at.cmplt(size).all(),
        "{at} lies outside the lattice region {size}"
    );
    ((at.y * size.z + at.z) * size.x + at.x) as usize
}
