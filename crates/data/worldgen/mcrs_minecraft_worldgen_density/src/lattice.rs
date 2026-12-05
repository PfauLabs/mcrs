use crate::cell_interpolation::CellInterpolation;
use glam::IVec3;
use mcrs_minecraft_noise::kernel::each_column;
use mcrs_minecraft_noise::sample_grid::SampleGrid;
use mcrs_minecraft_noise::strata::{AXIS_Y, Axes};
use mcrs_minecraft_numeric as numeric;

#[cfg(feature = "jit")]
pub(crate) const CELL_CORNERS: [IVec3; 8] = [
    IVec3::new(0, 0, 0),
    IVec3::new(0, 0, 1),
    IVec3::new(1, 0, 0),
    IVec3::new(1, 0, 1),
    IVec3::new(0, 1, 0),
    IVec3::new(0, 1, 1),
    IVec3::new(1, 1, 0),
    IVec3::new(1, 1, 1),
];

#[derive(Default)]
pub(crate) struct Lattice {
    volume: Option<SampleGrid>,
    direct: bool,
    pinned: bool,
    values: Vec<f32>,
}

impl Lattice {
    pub(crate) fn refill(
        &mut self,
        volume: &SampleGrid,
        axes: Axes,
        cell_xz: i32,
        cell_y: i32,
        fill: impl FnOnce(&SampleGrid, &mut [f32]),
    ) {
        let direct = is_lattice_volume(volume, cell_xz, cell_y);
        let lattice = if direct {
            *volume
        } else {
            lattice_volume(volume, axes, cell_xz, cell_y)
        };
        if self.covers(&lattice) {
            return;
        }
        self.volume = Some(lattice);
        self.direct = direct;
        self.pinned = false;
        self.values.clear();
        self.values.resize(lattice.len(), 0.0);
        fill(&lattice, &mut self.values);
    }

    pub(crate) fn pin(&mut self, volume: &SampleGrid, values: &[f32]) {
        self.volume = Some(*volume);
        self.direct = false;
        self.pinned = true;
        self.values.clear();
        self.values.extend_from_slice(values);
    }

    pub(crate) fn fill(&self, out: &mut [f32], ext: &SampleGrid, cell_xz: i32, cell_y: i32) {
        let Some(lattice) = &self.volume else {
            out.fill(0.0);
            return;
        };
        let values = &self.values;
        if self.direct {
            each_column(out, ext, |run, ix, iz| {
                let bx = ext.block_x(ix as i32);
                let bz = ext.block_z(iz as i32);
                let source = lattice
                    .index_of_block(bx, ext.min_block().y, bz)
                    .and_then(|base| values.get(base..base + run.len()));
                match source {
                    Some(source) => run.copy_from_slice(source),
                    None => run.fill(0.0),
                }
            });
        } else if ext.step_block() == IVec3::ONE {
            CellInterpolation::new(lattice, values, cell_xz, cell_y).fill_cells(out, ext);
        } else {
            each_column(out, ext, |run, ix, iz| {
                let bx = ext.block_x(ix as i32);
                let bz = ext.block_z(iz as i32);
                CellInterpolation::new(lattice, values, cell_xz, cell_y)
                    .fill_column(run, bx, bz, ext);
            });
        }
    }

    #[cfg(feature = "jit")]
    pub(crate) fn corners(&self, min: IVec3) -> Option<[f32; 8]> {
        let lattice = self.volume.filter(|_| !self.direct)?;
        let step = lattice.step_block();
        let offset = min - lattice.min_block();
        let x = numeric::floor_div(offset.x, step.x);
        let y = numeric::floor_div(offset.y, step.y);
        let z = numeric::floor_div(offset.z, step.z);
        Some(CELL_CORNERS.map(|corner| {
            let index = lattice.index_unchecked(x + corner.x, y + corner.y, z + corner.z);
            self.values.get(index).copied().unwrap_or_default()
        }))
    }

    fn covers(&self, wanted: &SampleGrid) -> bool {
        let Some(held) = self.volume.filter(|_| self.pinned) else {
            return false;
        };
        held.step_block() == wanted.step_block()
            && held.min_block().cmple(wanted.min_block()).all()
            && held.max_block().cmpge(wanted.max_block()).all()
    }
}

fn is_lattice_volume(volume: &SampleGrid, cell_xz: i32, cell_y: i32) -> bool {
    let (size, min, step) = (volume.size(), volume.min_block(), volume.step_block());
    (step.x == cell_xz || size.x == 1)
        && (step.y == cell_y || size.y == 1)
        && (step.z == cell_xz || size.z == 1)
        && numeric::floor_mod(min.x, cell_xz) == 0
        && numeric::floor_mod(min.y, cell_y) == 0
        && numeric::floor_mod(min.z, cell_xz) == 0
}

fn lattice_volume(volume: &SampleGrid, axes: Axes, cell_xz: i32, cell_y: i32) -> SampleGrid {
    let (size, min, step) = (volume.size(), volume.min_block(), volume.step_block());
    let last_y = if axes & AXIS_Y != 0 {
        min.y + (size.y - 1) * step.y
    } else {
        min.y
    };
    let cell = IVec3::new(cell_xz, cell_y, cell_xz);
    let first = IVec3::new(
        numeric::floor_div(min.x, cell_xz),
        numeric::floor_div(min.y, cell_y),
        numeric::floor_div(min.z, cell_xz),
    );
    let last = IVec3::new(
        numeric::floor_div(min.x + (size.x - 1) * step.x, cell_xz),
        numeric::floor_div(last_y, cell_y),
        numeric::floor_div(min.z + (size.z - 1) * step.z, cell_xz),
    );
    SampleGrid::new(last - first + IVec3::splat(2), first * cell, cell)
}
