use crate::cell_frame::CellFrame;
use crate::cell_lowering::LoweredCell;
use crate::lane_emitter::{GRADIENTS, LANES};
use core::ops::Range;
use mcrs_minecraft_noise::sample_grid::SampleGrid;

pub(crate) struct CellKernel {
    lowered: LoweredCell,
    y_inputs: Vec<f32>,
    xz_count: usize,
}

impl CellKernel {
    pub(crate) fn new(lowered: LoweredCell, y_inputs: Vec<f32>, xz_count: usize) -> Self {
        Self {
            lowered,
            y_inputs,
            xz_count,
        }
    }

    pub(crate) fn holds(&self, rows: usize) -> bool {
        rows <= self.lowered.padded_rows
    }

    pub(crate) fn call<'o>(
        &self,
        xz: &[f32],
        column_xz: &[f64],
        scratch: &mut Vec<f32>,
        out: &'o mut Vec<f32>,
        groups: Range<usize>,
    ) -> Option<&'o [f32]> {
        let lowered = &self.lowered;
        let columns = column_xz.len() / 2;
        if xz.len() < self.xz_count.checked_mul(columns)?
            || groups.start > groups.end
            || groups.end > lowered.padded_rows / LANES
        {
            return None;
        }
        let scratch_len = lowered.scratch_len.checked_mul(columns)?;
        let out_len = lowered.padded_rows.checked_mul(columns)?;
        if scratch.len() < scratch_len {
            scratch.resize(scratch_len, 0.0);
        }
        if out.len() < out_len {
            out.resize(out_len, 0.0);
        }
        let frame = CellFrame {
            perms: lowered.perms.as_ptr(),
            offsets: lowered.offsets.as_ptr(),
            gradients: GRADIENTS.as_ptr(),
            y_inputs: self.y_inputs.as_ptr(),
            xz_inputs: xz.as_ptr(),
            scratch: scratch.as_mut_ptr(),
            out: out.as_mut_ptr(),
            y_octaves: lowered.y_octaves.as_ptr(),
            columns: i64::try_from(columns).ok()?,
            first_group: i64::try_from(groups.start).ok()?,
            end_group: i64::try_from(groups.end).ok()?,
            column_xz: column_xz.as_ptr(),
            pitch: i64::try_from(lowered.scratch_len * 4).ok()?,
            octaves: lowered.records.as_ptr(),
        };
        // SAFETY: the kernel visits columns `0..columns` and row groups `groups`, which the
        // check above keeps inside `padded_rows`. Column `c` reads its slot of each of the
        // `xz_count` planes of `xz` and two values of `column_xz`, works in `scratch_len` floats
        // of `scratch` at `c * scratch_len`, and writes `padded_rows` floats of `out` at
        // `c * padded_rows`; the three buffers hold at least that much. The tables the frame
        // names are owned by `self` and outlive the call, and `scratch` and `out` are exclusive
        // borrows no other pointer aliases.
        unsafe { (lowered.code.entry())(&frame) };
        out.get(..out_len)
    }

    pub(crate) fn copy_rows(
        &self,
        padded: &[f32],
        volume: &SampleGrid,
        first_row: usize,
        out: &mut [f32],
    ) -> Option<()> {
        let size = volume.size();
        let rows = usize::try_from(size.y).ok()?;
        for z in 0..size.z {
            for x in 0..size.x {
                let column = usize::try_from(x + z * size.x).ok()?;
                let from = column * self.lowered.padded_rows + first_row;
                let to = volume.index_unchecked(x, 0, z);
                let source = padded.get(from..from + rows)?;
                out.get_mut(to..to + rows)?.copy_from_slice(source);
            }
        }
        Some(())
    }
}
