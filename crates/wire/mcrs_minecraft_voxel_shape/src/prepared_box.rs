use glam::Vec3;
use mcrs_minecraft_core::{Axis, Direction};

use crate::Aabb;
use crate::face_mask::{FACE_MASK_EMPTY, FACE_MASK_FULL, FACE_RESOLUTION, FaceMask};

pub(crate) const EPSILON: f32 = 1.0e-6;
const GRID_TOLERANCE: f32 = 1.0e-3;
const R: i32 = FACE_RESOLUTION as i32;

pub(crate) struct PreparedBox {
    pub(crate) lo: [f32; 3],
    pub(crate) hi: [f32; 3],
    pub(crate) cell_lo: [i32; 3],
    pub(crate) cell_hi: [i32; 3],
}

impl PreparedBox {
    pub(crate) fn clip(b: &Aabb, off_grid: &mut bool) -> Option<PreparedBox> {
        let lo = b.min.max(Vec3::ZERO);
        let hi = b.max.min(Vec3::ONE);
        if (hi - lo).min_element() < EPSILON {
            return None;
        }
        let mut cell_lo = lo.to_array().map(|c| snap(c, off_grid));
        let mut cell_hi = hi.to_array().map(|c| snap(c, off_grid));
        for (cell_lo, cell_hi) in cell_lo.iter_mut().zip(&mut cell_hi) {
            if *cell_hi <= *cell_lo {
                *cell_lo = (*cell_lo).min(R - 1);
                *cell_hi = *cell_lo + 1;
            }
        }
        Some(PreparedBox {
            lo: lo.into(),
            hi: hi.into(),
            cell_lo,
            cell_hi,
        })
    }
}

fn snap(coord: f32, off_grid: &mut bool) -> i32 {
    let scaled = coord * R as f32;
    let rounded = libm::roundf(scaled);
    if libm::fabsf(scaled - rounded) > GRID_TOLERANCE {
        *off_grid = true;
    }
    (rounded as i32).clamp(0, R)
}

pub(crate) const fn face_axis(dir: Direction) -> (Axis, bool) {
    (dir.axis(), dir.is_positive())
}

pub(crate) const fn along<T: Copy>(axis: Axis, v: [T; 3]) -> T {
    let [x, y, z] = v;
    match axis {
        Axis::X => x,
        Axis::Y => y,
        Axis::Z => z,
    }
}

pub(crate) const fn tangent_axes(axis: Axis) -> (Axis, Axis) {
    match axis {
        Axis::X => (Axis::Y, Axis::Z),
        Axis::Y => (Axis::X, Axis::Z),
        Axis::Z => (Axis::X, Axis::Y),
    }
}

pub(crate) fn fill(mask: &mut FaceMask, u_lo: i32, u_hi: i32, v_lo: i32, v_hi: i32) {
    for v in v_lo..v_hi {
        for u in u_lo..u_hi {
            let bit = (v * R + u) as usize;
            if let Some(word) = mask.get_mut(bit >> 6) {
                *word |= 1 << (bit & 63);
            }
        }
    }
}

pub(crate) fn fills_unit_cube(prepared: &[PreparedBox]) -> bool {
    (0..R).all(|y| {
        let mut layer = FACE_MASK_EMPTY;
        for p in prepared {
            if p.cell_lo[1] <= y && y < p.cell_hi[1] {
                fill(
                    &mut layer,
                    p.cell_lo[0],
                    p.cell_hi[0],
                    p.cell_lo[2],
                    p.cell_hi[2],
                );
            }
        }
        layer == FACE_MASK_FULL
    })
}
