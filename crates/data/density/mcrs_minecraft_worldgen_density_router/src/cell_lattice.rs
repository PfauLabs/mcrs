use core::num::NonZeroUsize;
use glam::IVec3;
use mcrs_minecraft_noise::interval::Interval;
use mcrs_minecraft_noise::jmath::{lerp, mul_add};
use mcrs_minecraft_noise::sample_grid::SampleGrid;
#[cfg(feature = "jit")]
use mcrs_minecraft_worldgen_density::density_node::NodeId;
#[cfg(feature = "jit")]
use mcrs_minecraft_worldgen_density::program::Program;
use mcrs_minecraft_worldgen_density::program::Workspace;
#[cfg(feature = "jit")]
use mcrs_minecraft_worldgen_density_jit::CellJit;
#[cfg(feature = "jit")]
pub use mcrs_minecraft_worldgen_density_jit::JitBuffers;

#[cfg(not(feature = "jit"))]
#[derive(Default)]
pub struct JitBuffers;

pub struct CellLattice {
    volume: SampleGrid,
    width: usize,
    values: Vec<f32>,
}

impl Default for CellLattice {
    fn default() -> Self {
        Self {
            volume: SampleGrid::point(IVec3::ZERO),
            width: 0,
            values: Vec::new(),
        }
    }
}

impl CellLattice {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.values.is_empty()
    }

    #[must_use]
    pub fn holds_cell_row(&self, cell_y: i32) -> bool {
        cell_y + 1 < self.volume.size().y
    }

    pub fn lend(
        &mut self,
        x: i32,
        z: i32,
        column: &[f32],
        stride: usize,
        rows: usize,
    ) -> Option<()> {
        let stride_of_volume = self.volume.point_count();
        let first = self.volume.index_unchecked(x, 0, z);
        for k in 0..self.width {
            let at = k * stride_of_volume + first;
            let source = column.get(k * stride..k * stride + rows)?;
            self.values.get_mut(at..at + rows)?.copy_from_slice(source);
        }
        Some(())
    }

    #[inline]
    pub fn copy_column(&self, x: i32, z: i32, out: &mut Vec<f32>) -> Option<usize> {
        let rows = usize::try_from(self.volume.size().y).ok()?;
        let first = self.volume.index_unchecked(x, 0, z);
        out.clear();
        for k in 0..self.width {
            let at = k * self.volume.point_count() + first;
            out.extend_from_slice(self.values.get(at..at + rows)?);
        }
        Some(rows)
    }

    #[inline]
    pub fn copy_block(&mut self, block: &CellLattice, origin: IVec3) -> Option<()> {
        if block.width != self.width {
            return None;
        }
        let size = block.volume.size();
        let rows = usize::try_from(size.y).ok()?;
        for z in 0..size.z {
            for x in 0..size.x {
                let from = block.volume.index_unchecked(x, 0, z);
                let to = self
                    .volume
                    .index_unchecked(origin.x + x, origin.y, origin.z + z);
                for k in 0..self.width {
                    let source = block.values.get(
                        k * block.volume.point_count() + from
                            ..k * block.volume.point_count() + from + rows,
                    )?;
                    let at = k * self.volume.point_count() + to;
                    let target = self.values.get_mut(at..at + rows)?;
                    for (value, &bound) in target.iter_mut().zip(source) {
                        *value = bound;
                    }
                }
            }
        }
        Some(())
    }

    pub fn corner_bounds(&self, at: IVec3, out: &mut Vec<Interval>) {
        self.region_bounds(at, at + IVec3::ONE, out);
    }

    pub fn region_bounds(&self, first: IVec3, last: IVec3, out: &mut Vec<Interval>) {
        out.clear();
        for k in 0..self.width {
            let row = self.row(k).unwrap_or_default();
            out.push(region_hull(row, &self.volume, first, last));
        }
    }

    pub fn sampled_bounds(&self, at: IVec3, cell: IVec3, out: &mut Vec<Interval>) {
        out.clear();
        for k in 0..self.width {
            let row = self.row(k).unwrap_or_default();
            out.push(sampled_range(cell, |dx, dy, dz| {
                let index = self.volume.index_unchecked(at.x + dx, at.y + dy, at.z + dz);
                row.get(index).copied().unwrap_or_default()
            }));
        }
    }

    pub(crate) fn reset(&mut self, volume: &SampleGrid, width: usize) {
        self.volume = *volume;
        self.width = width;
        self.values.clear();
        self.values.resize(width * volume.point_count(), 0.0);
    }

    #[inline]
    pub(crate) fn fill_rows<T>(
        &mut self,
        items: impl ExactSizeIterator<Item = T>,
        mut fill: impl FnMut(T, &SampleGrid, &mut [f32]) -> bool,
    ) -> bool {
        let Some(count) = NonZeroUsize::new(self.volume.point_count()) else {
            return false;
        };
        if Some(self.values.len()) != items.len().checked_mul(count.get()) {
            return false;
        }
        let volume = self.volume;
        let mut rest = self.values.as_mut_slice();
        let rows = core::iter::from_fn(|| rest.split_off_mut(..count.get()));
        items.zip(rows).all(|(item, row)| fill(item, &volume, row))
    }

    pub(crate) fn pin(&self, ws: &mut Workspace, cells: impl Iterator<Item = Option<usize>>) {
        let Some(count) = NonZeroUsize::new(self.volume.point_count()) else {
            return;
        };
        let mut rest = self.values.as_slice();
        let rows = core::iter::from_fn(|| rest.split_off(..count.get()));
        for (cell, row) in cells.zip(rows) {
            if let Some(cell) = cell {
                ws.pin_lattice(cell, &self.volume, row);
            }
        }
    }

    pub(crate) fn row_hull(&self, k: usize, at: IVec3) -> Option<Interval> {
        Some(region_hull(self.row(k)?, &self.volume, at, at + IVec3::ONE))
    }

    #[cfg(feature = "jit")]
    pub(crate) fn fill_jit(
        &mut self,
        cell: &CellJit,
        program: &Program,
        ws: &mut Workspace,
        buffers: &mut JitBuffers,
        seed: impl Fn(NodeId, &SampleGrid, &mut [f32]) -> Option<()>,
    ) -> bool {
        cell.fill(program, ws, buffers, &self.volume, seed, &mut self.values)
    }

    fn row(&self, k: usize) -> Option<&[f32]> {
        let stride = self.volume.point_count();
        self.values.get(k * stride..(k + 1) * stride)
    }
}

fn sampled_range(cell: IVec3, corner: impl Fn(i32, i32, i32) -> f32) -> Interval {
    let inv_xz = 1.0 / cell.x as f32;
    let inv_y = 1.0 / cell.y as f32;
    let (c000, c001) = (corner(0, 0, 0), corner(0, 0, 1));
    let (c100, c101) = (corner(1, 0, 0), corner(1, 0, 1));
    let (c010, c011) = (corner(0, 1, 0), corner(0, 1, 1));
    let (c110, c111) = (corner(1, 1, 0), corner(1, 1, 1));

    let (mut lo, mut hi) = (f32::INFINITY, f32::NEG_INFINITY);
    let mut see = |v: f32| {
        lo = lo.min(v);
        hi = hi.max(v);
    };
    for dz in [0, cell.z - 1] {
        let alpha_z = dz as f32 * inv_xz;
        let v00 = lerp(alpha_z, c000, c001);
        let v10 = lerp(alpha_z, c100, c101);
        let v01 = lerp(alpha_z, c010, c011);
        let v11 = lerp(alpha_z, c110, c111);
        for dx in [0, cell.x - 1] {
            let alpha_x = dx as f32 * inv_xz;
            let bottom = lerp(alpha_x, v00, v10);
            let top = lerp(alpha_x, v01, v11);
            let step = (top - bottom) * inv_y;
            let mut value = mul_add(step, 0.0, bottom);
            see(value);
            for _ in 1..cell.y {
                value += step;
            }
            see(value);
        }
    }
    let slop = 2.0 * cell.y as f32 * f32::EPSILON * lo.abs().max(hi.abs());
    Interval::of(lo - slop, hi + slop)
}

fn region_hull(row: &[f32], lattice: &SampleGrid, first: IVec3, last: IVec3) -> Interval {
    let (mut lo, mut hi) = (f32::INFINITY, f32::NEG_INFINITY);
    for z in first.z..=last.z {
        for x in first.x..=last.x {
            for y in first.y..=last.y {
                let v = row
                    .get(lattice.index_unchecked(x, y, z))
                    .copied()
                    .unwrap_or_default();
                lo = lo.min(v);
                hi = hi.max(v);
            }
        }
    }
    interpolation_hull(Interval::of(lo, hi), lattice.step_block().y)
}

pub(crate) fn interpolation_hull(corners: Interval, cell_y: i32) -> Interval {
    if corners.is_nai() {
        return corners;
    }
    let magnitude = corners.min().abs().max(corners.max().abs());
    let slop = (cell_y as f32 + 20.0) * f32::EPSILON * magnitude;
    Interval::of(corners.min() - slop, corners.max() + slop)
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::UVec3;
    use mcrs_minecraft_core::Axis;
    use mcrs_minecraft_noise::sample_grid::{GridStep, SampleGrid};
    use mcrs_minecraft_noise::strata::{ALL_AXES, AXIS_X, AXIS_Y, Axes};
    use mcrs_minecraft_worldgen_density::density_node::{Node, UnaryOp};
    use mcrs_minecraft_worldgen_density::gradient::GradientParams;
    use mcrs_minecraft_worldgen_density::program::{Program, Workspace};
    use mcrs_minecraft_worldgen_density_function::Tiling;

    fn interpolated_program(cell: GridStep) -> Program {
        let gradient = |axis: Axis, from_value: f32, to_value: f32| {
            Node::Gradient(
                GradientParams::new(
                    axis,
                    Tiling::ClampToEdge,
                    -128.0,
                    128.0,
                    from_value,
                    to_value,
                )
                .unwrap(),
            )
        };
        let nodes = vec![
            gradient(Axis::X, -3.0, 5.0),
            gradient(Axis::Y, -7.0, 7.0),
            Node::Binary {
                op: mcrs_minecraft_worldgen_density::density_node::BinaryOp::Mul,
                a: 0,
                b: 1,
            },
            Node::Unary {
                op: UnaryOp::Squeeze,
                input: 2,
            },
            Node::Interpolated {
                input: 3,
                cell_xz: cell.x,
                cell_y: cell.y,
                cell: 0,
            },
        ];
        let axes: Vec<Axes> = vec![AXIS_X, AXIS_Y, AXIS_X | AXIS_Y, AXIS_X | AXIS_Y, ALL_AXES];
        let ranges = vec![Interval::INFINITE; nodes.len()];
        Program::new(nodes, axes, ranges, vec![4], Vec::new())
            .expect("one axis set and one range per node")
    }

    #[test]
    fn a_sampled_range_contains_every_value_the_fill_writes() {
        const CELL: IVec3 = IVec3::new(4, 8, 4);
        const STEP: GridStep = GridStep::of(CELL).unwrap();
        let program = interpolated_program(STEP);
        let mut ws = Workspace::new();
        let (mut checked, mut tighter) = (0, 0);

        for base_z in [-64, -8, 0, 12, 40] {
            for base_x in [-32, -4, 0, 16, 48] {
                for base_y in [-64, -8, 0, 24, 56] {
                    let origin = IVec3::new(base_x, base_y, base_z);

                    let lattice = SampleGrid::new(UVec3::splat(2), origin, STEP);
                    let mut corners = vec![0.0f32; lattice.point_count()];
                    program.fill(&mut ws, &lattice, 0, &mut corners);
                    let bound = sampled_range(CELL, |dx, dy, dz| {
                        corners[lattice.index_unchecked(dx, dy, dz)]
                    });

                    let blocks = SampleGrid::dense(CELL.as_uvec3(), origin);
                    let mut values = vec![0.0f32; blocks.point_count()];
                    program.fill(&mut ws, &blocks, 0, &mut values);

                    for (at, &value) in values.iter().enumerate() {
                        assert!(
                            value >= bound.min() && value <= bound.max(),
                            "cell at {origin}: block {at} is {value:e}, outside [{:e}, {:e}]",
                            bound.min(),
                            bound.max()
                        );
                        checked += 1;
                    }

                    let hull = corners
                        .iter()
                        .fold(Interval::NAI, |acc, &v| acc.union_value(v));
                    if bound.max() - bound.min() < hull.max() - hull.min() {
                        tighter += 1;
                    }
                }
            }
        }
        assert_eq!(checked, 125 * 128);
        assert!(
            tighter > 40,
            "only {tighter} of 125 cells came out tighter than the corner hull"
        );
    }

    #[test]
    fn a_corner_hull_contains_every_value_the_fill_writes_at_a_large_magnitude() {
        const CELL: IVec3 = IVec3::new(4, 8, 4);
        const STEP: GridStep = GridStep::of(CELL).unwrap();
        let nodes = vec![
            Node::Gradient(
                GradientParams::new(
                    Axis::Y,
                    Tiling::ClampToEdge,
                    0.0,
                    8.0,
                    16_777_238.0,
                    16_777_248.0,
                )
                .unwrap(),
            ),
            Node::Interpolated {
                input: 0,
                cell_xz: STEP.x,
                cell_y: STEP.y,
                cell: 0,
            },
        ];
        let program = Program::new(
            nodes,
            vec![AXIS_Y, ALL_AXES],
            vec![Interval::INFINITE; 2],
            vec![1],
            Vec::new(),
        )
        .expect("one axis set and one range per node");
        let mut ws = Workspace::new();

        let lattice = SampleGrid::new(UVec3::splat(2), IVec3::ZERO, STEP);
        let mut corners = vec![0.0f32; lattice.point_count()];
        program.fill(&mut ws, &lattice, 0, &mut corners);
        let mut hull = Vec::new();
        CellLattice {
            volume: lattice,
            width: 1,
            values: corners.clone(),
        }
        .corner_bounds(IVec3::ZERO, &mut hull);

        let blocks = SampleGrid::dense(CELL.as_uvec3(), IVec3::ZERO);
        let mut values = vec![0.0f32; blocks.point_count()];
        program.fill(&mut ws, &blocks, 0, &mut values);
        for (at, &value) in values.iter().enumerate() {
            assert!(
                hull[0].contains(value),
                "block {at} is {value}, outside the corner hull {:?} of {corners:?}",
                hull[0]
            );
        }
    }
}
