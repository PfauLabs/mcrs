use core::num::NonZeroU32;

use glam::IVec3;
use mcrs_minecraft_noise::jmath;
use mcrs_minecraft_noise::sample_grid::SampleGrid;
use mcrs_minecraft_numeric::Divisor;

pub(crate) struct CellInterpolation<'a> {
    lattice: &'a SampleGrid,
    values: &'a [f32],
    cell_xz: Divisor<NonZeroU32>,
    cell_y: Divisor<NonZeroU32>,
}

impl<'a> CellInterpolation<'a> {
    pub(crate) fn new(
        lattice: &'a SampleGrid,
        values: &'a [f32],
        cell_xz: Divisor<NonZeroU32>,
        cell_y: Divisor<NonZeroU32>,
    ) -> Self {
        Self {
            lattice,
            values,
            cell_xz,
            cell_y,
        }
    }

    pub(crate) fn fill_column(&self, out: &mut [f32], bx: i32, bz: i32, ext: &SampleGrid) {
        let Self {
            lattice,
            values,
            cell_xz: xz,
            cell_y: cy,
        } = *self;
        let (cell_xz, cell_y) = (xz.get(), cy.get());
        let inv_xz = 1.0 / cell_xz as f32;
        let inv_y = 1.0 / cell_y as f32;
        let x_in_cell = xz.floor_mod(bx);
        let z_in_cell = xz.floor_mod(bz);
        let alpha_x = x_in_cell as f32 * inv_xz;
        let alpha_z = z_in_cell as f32 * inv_xz;
        let ix = (bx - x_in_cell - lattice.min_block().x) / cell_xz;
        let iz = (bz - z_in_cell - lattice.min_block().z) / cell_xz;
        let first_cell_y = cy.floor_div(lattice.min_block().y);
        let min_y = ext.min_block().y;
        let step_y = ext.step_block().y;

        let mut i = 0usize;
        while i < out.len() {
            let mut block_y = min_y + i as i32 * step_y;
            let cell_base = cy.floor_div(block_y) * cell_y;
            let iy = cell_base / cell_y - first_cell_y;
            let corner = |dx, dy, dz| {
                let index = lattice.index_unchecked(ix + dx, iy + dy, iz + dz);
                values.get(index).copied().unwrap_or_default()
            };
            let v00 = jmath::lerp(alpha_z, corner(0, 0, 0), corner(0, 0, 1));
            let v10 = jmath::lerp(alpha_z, corner(1, 0, 0), corner(1, 0, 1));
            let v01 = jmath::lerp(alpha_z, corner(0, 1, 0), corner(0, 1, 1));
            let v11 = jmath::lerp(alpha_z, corner(1, 1, 0), corner(1, 1, 1));
            let bottom = jmath::lerp(alpha_x, v00, v10);
            let top = jmath::lerp(alpha_x, v01, v11);
            let value_step = (top - bottom) * inv_y;
            let mut ramp = YRamp::new(bottom, value_step, (min_y - cell_base).max(0));

            let cell_end = cell_base + cell_y;
            while i < out.len() && block_y < cell_end {
                if let Some(slot) = out.get_mut(i) {
                    *slot = ramp.at(block_y - cell_base);
                }
                i += 1;
                block_y += step_y;
            }
        }
    }

    pub(crate) fn fill_cells(&self, out: &mut [f32], ext: &SampleGrid) {
        let (xz, cy) = (self.cell_xz, self.cell_y);
        let (cell_xz, cell_y) = (xz.get(), cy.get());
        let min = ext.min_block();
        let max = min + ext.size() - IVec3::ONE;
        for cell_z in xz.floor_div(min.z)..=xz.floor_div(max.z) {
            for cell_x in xz.floor_div(min.x)..=xz.floor_div(max.x) {
                for cell_y_index in cy.floor_div(min.y)..=cy.floor_div(max.y) {
                    let base =
                        IVec3::new(cell_x * cell_xz, cell_y_index * cell_y, cell_z * cell_xz);
                    self.fill_cell(out, ext, base);
                }
            }
        }
    }

    fn fill_cell(&self, out: &mut [f32], ext: &SampleGrid, base: IVec3) {
        let Self {
            lattice,
            values,
            cell_xz: xz,
            cell_y: cy,
        } = *self;
        let (cell_xz, cell_y) = (xz.get(), cy.get());
        let inv_xz = 1.0 / cell_xz as f32;
        let inv_y = 1.0 / cell_y as f32;
        let min = ext.min_block();
        let max = min + ext.size() - IVec3::ONE;
        let lattice_min = lattice.min_block();
        let lz = xz.floor_div(base.z - lattice_min.z);
        let dz0 = (min.z - base.z).max(0);
        let dz1 = (max.z - base.z).min(cell_xz - 1);
        let lx = xz.floor_div(base.x - lattice_min.x);
        let dx0 = (min.x - base.x).max(0);
        let dx1 = (max.x - base.x).min(cell_xz - 1);
        let ly = cy.floor_div(base.y - lattice_min.y);
        let dy0 = (min.y - base.y).max(0);
        let dy1 = (max.y - base.y).min(cell_y - 1);
        let rows = (dy1 - dy0 + 1) as usize;

        let corner = |dx, dy, dz| {
            let index = lattice.index_unchecked(lx + dx, ly + dy, lz + dz);
            values.get(index).copied().unwrap_or_default()
        };
        let (c000, c001) = (corner(0, 0, 0), corner(0, 0, 1));
        let (c100, c101) = (corner(1, 0, 0), corner(1, 0, 1));
        let (c010, c011) = (corner(0, 1, 0), corner(0, 1, 1));
        let (c110, c111) = (corner(1, 1, 0), corner(1, 1, 1));

        for dz in dz0..=dz1 {
            let alpha_z = dz as f32 * inv_xz;
            let v00 = jmath::lerp(alpha_z, c000, c001);
            let v10 = jmath::lerp(alpha_z, c100, c101);
            let v01 = jmath::lerp(alpha_z, c010, c011);
            let v11 = jmath::lerp(alpha_z, c110, c111);
            let out_z = base.z + dz - min.z;
            for dx in dx0..=dx1 {
                let alpha_x = dx as f32 * inv_xz;
                let bottom = jmath::lerp(alpha_x, v00, v10);
                let top = jmath::lerp(alpha_x, v01, v11);
                let value_step = (top - bottom) * inv_y;
                let start = ext.index_unchecked(base.x + dx - min.x, base.y + dy0 - min.y, out_z);
                let run = out.get_mut(start..start + rows).unwrap_or_default();
                fill_rows(run, bottom, value_step, dy0);
            }
        }
    }
}

struct YRamp {
    value: f32,
    step: f32,
    row: i32,
}

impl YRamp {
    #[inline(always)]
    fn new(bottom: f32, step: f32, first: i32) -> Self {
        Self {
            value: jmath::mul_add(step, first as f32, bottom),
            step,
            row: first,
        }
    }

    #[inline(always)]
    fn at(&mut self, local: i32) -> f32 {
        while self.row < local {
            self.value += self.step;
            self.row += 1;
        }
        self.value
    }
}

#[inline(always)]
fn fill_rows(out: &mut [f32], bottom: f32, step: f32, first: i32) {
    let mut ramp = YRamp::new(bottom, step, first);
    for (k, slot) in out.iter_mut().enumerate() {
        *slot = ramp.at(first + k as i32);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ramp_at_a_rounding_boundary() -> ([f32; 8], [f32; 8], f32, f32) {
        let (bottom, step) = (1.0_f32, 0.1_f32);
        let mut rows = [0.0f32; 8];
        fill_rows(&mut rows, bottom, step, 0);

        let mut accumulated = [0.0f32; 8];
        let mut value = bottom;
        for slot in &mut accumulated {
            *slot = value;
            value += step;
        }
        (rows, accumulated, bottom, step)
    }

    #[test]
    fn the_ramp_accumulates_a_row_at_a_time() {
        let (rows, accumulated, bottom, step) = ramp_at_a_rounding_boundary();
        assert_ne!(
            accumulated[7],
            jmath::mul_add(step, 7.0, bottom),
            "the operands must separate the two forms"
        );
        assert_eq!(rows, accumulated);
    }
}
