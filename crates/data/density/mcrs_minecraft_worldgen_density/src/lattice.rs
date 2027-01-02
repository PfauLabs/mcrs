use crate::cell_interpolation::CellInterpolation;
use core::num::NonZeroU32;
use glam::IVec3;
use mcrs_minecraft_noise::kernel::each_column;
use mcrs_minecraft_noise::sample_grid::{GridStep, SampleGrid};
use mcrs_minecraft_noise::strata::{AXIS_Y, Axes};

use mcrs_minecraft_numeric::Divisor;

const CELL_CORNERS: [IVec3; 8] = [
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
    #[inline]
    pub(crate) fn refill(
        &mut self,
        volume: &SampleGrid,
        axes: Axes,
        cell_xz: Divisor<NonZeroU32>,
        cell_y: Divisor<NonZeroU32>,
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
        self.values.resize(lattice.point_count(), 0.0);
        fill(&lattice, &mut self.values);
    }

    pub(crate) fn pin(&mut self, volume: &SampleGrid, values: &[f32]) {
        self.volume = Some(*volume);
        self.direct = false;
        self.pinned = true;
        self.values.clear();
        self.values.extend_from_slice(values);
    }

    #[inline]
    pub(crate) fn fill(
        &self,
        out: &mut [f32],
        ext: &SampleGrid,
        cell_xz: Divisor<NonZeroU32>,
        cell_y: Divisor<NonZeroU32>,
    ) {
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
                    Some(source) => {
                        for (value, &corner) in run.iter_mut().zip(source) {
                            *value = corner;
                        }
                    }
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

    #[inline]
    pub(crate) fn corners(&self, min: IVec3) -> Option<[f32; 8]> {
        let lattice = self.volume.filter(|_| !self.direct)?;
        let step = lattice.step();
        let offset = min - lattice.min_block();
        let x = step.x.floor_div(offset.x);
        let y = step.y.floor_div(offset.y);
        let z = step.z.floor_div(offset.z);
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

fn is_lattice_volume(
    volume: &SampleGrid,
    cell_xz: Divisor<NonZeroU32>,
    cell_y: Divisor<NonZeroU32>,
) -> bool {
    let (size, min, step) = (volume.size(), volume.min_block(), volume.step());
    (step.x == cell_xz || size.x == 1)
        && (step.y == cell_y || size.y == 1)
        && (step.z == cell_xz || size.z == 1)
        && cell_xz.floor_mod(min.x) == 0
        && cell_y.floor_mod(min.y) == 0
        && cell_xz.floor_mod(min.z) == 0
}

fn lattice_volume(
    volume: &SampleGrid,
    axes: Axes,
    cell_xz: Divisor<NonZeroU32>,
    cell_y: Divisor<NonZeroU32>,
) -> SampleGrid {
    let (size, min, step) = (volume.size(), volume.min_block(), volume.step_block());
    let last_y = if axes & AXIS_Y != 0 {
        min.y + (size.y - 1) * step.y
    } else {
        min.y
    };
    let cell = GridStep {
        x: cell_xz,
        y: cell_y,
        z: cell_xz,
    };
    let first = IVec3::new(
        cell_xz.floor_div(min.x),
        cell_y.floor_div(min.y),
        cell_xz.floor_div(min.z),
    );
    let last = IVec3::new(
        cell_xz.floor_div(min.x + (size.x - 1) * step.x),
        cell_y.floor_div(last_y),
        cell_xz.floor_div(min.z + (size.z - 1) * step.z),
    );
    SampleGrid::new(
        (last - first + IVec3::splat(2)).as_uvec3(),
        first * cell.to_ivec3(),
        cell,
    )
}
