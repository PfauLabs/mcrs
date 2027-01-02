use crate::cell::{CELL_BOUNDS_SLACK, CellBounds};
use crate::cell_lattice::{CellLattice, interpolation_hull};
use crate::column_seeds::ColumnSeeds;
use crate::interval_memo::{DoneIntervals, Lifetime};
use crate::router_key::RouterKey;
use glam::{IVec3, UVec3};
use mcrs_minecraft_noise::interval::Interval;
use mcrs_minecraft_noise::sample_grid::SampleGrid;
use mcrs_minecraft_noise::strata::{AXIS_Y, NO_AXES};
use mcrs_minecraft_worldgen_density::bounds::{Bounds, node_bounds};
use mcrs_minecraft_worldgen_density::density_node::{Node, NodeId};
use mcrs_minecraft_worldgen_density::program::{Gather, Program, SeededPlan, Workspace};
use mcrs_minecraft_worldgen_density::program_error::ScheduleError;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Term {
    Unused,
    Fixed,
    Exact,
    Banded,
    Varying,
}

pub(crate) struct ColumnBound {
    key: RouterKey,
    target: NodeId,
    gather: Option<Gather>,
    seeded: Box<[SeededPlan]>,
    lifetimes: Box<[Lifetime]>,
}

impl ColumnBound {
    pub(crate) fn new(
        program: &mut Program,
        key: RouterKey,
        target: NodeId,
        cells: &CellBounds,
    ) -> Result<Option<Self>, ScheduleError> {
        let len = program.nodes().len();
        let Some((terms, fixed)) = Self::classify(program, target) else {
            return Ok(None);
        };

        let mut needed = vec![false; len];
        if terms.get(target as usize) == Some(&Term::Exact)
            && let Some(needed) = needed.get_mut(target as usize)
        {
            *needed = true;
        }
        for (id, _) in (0..=target)
            .zip(&terms)
            .filter(|(_, term)| **term == Term::Varying)
        {
            program.node(id).visit_inputs(&mut |dep| {
                if let Some(needed) = needed.get_mut(dep as usize) {
                    *needed = true;
                }
            });
        }
        let mut frontier = Vec::new();
        let mut lifetimes = Vec::with_capacity(len);
        for (id, ((term, &bound), &needed)) in (0..).zip(terms.iter().zip(&fixed).zip(&needed)) {
            let lifetime = match term {
                Term::Fixed => Lifetime::Fixed(bound),
                Term::Exact if needed => {
                    frontier.push(id);
                    Lifetime::Seeded(frontier.len() - 1)
                }
                Term::Exact | Term::Unused => Lifetime::Fixed(Interval::NAI),
                Term::Banded => Lifetime::Band,
                Term::Varying => Lifetime::Evaluation,
            };
            lifetimes.push(lifetime);
        }

        let (gather, seeded) = if frontier.is_empty() {
            (None, Vec::new())
        } else {
            let Some(gather) = program.gather(&frontier)? else {
                return Ok(None);
            };
            let seeded = cells.seeded_plans(program, &gather)?;
            (Some(gather), seeded)
        };
        Ok(Some(Self {
            key,
            target,
            gather,
            seeded: seeded.into_boxed_slice(),
            lifetimes: lifetimes.into_boxed_slice(),
        }))
    }

    fn classify(program: &Program, target: NodeId) -> Option<(Vec<Term>, Vec<Interval>)> {
        let len = program.nodes().len();
        let reached = Self::reached(program, target)?;
        let mut terms = vec![Term::Unused; len];
        let mut fixed = vec![Interval::NAI; len];
        for id in 0..=target {
            if reached.get(id as usize) != Some(&true) {
                continue;
            }
            let node = program.node(id);
            let axes = program.axes_of(id);
            let term = if axes != NO_AXES && axes & AXIS_Y == 0 {
                Term::Exact
            } else {
                let mut term = if matches!(node, Node::Gradient(_)) {
                    Term::Banded
                } else {
                    Term::Fixed
                };
                node.visit_inputs(&mut |dep| match terms.get(dep as usize) {
                    Some(Term::Exact | Term::Varying) => term = Term::Varying,
                    Some(Term::Banded) if term == Term::Fixed => term = Term::Banded,
                    _ => {}
                });
                term
            };
            if let Node::FindTopSurface { upper_bound, .. } = node
                && term != Term::Exact
                && matches!(
                    terms.get(*upper_bound as usize),
                    Some(Term::Banded | Term::Varying)
                )
            {
                return None;
            }
            if term == Term::Fixed {
                let at = |dep: NodeId| fixed.get(dep as usize).copied().unwrap_or(Interval::NAI);
                let bound = term_bound(node, IVec3::ZERO, IVec3::ZERO, at)?;
                *fixed.get_mut(id as usize)? = bound;
            }
            *terms.get_mut(id as usize)? = term;
        }
        Some((terms, fixed))
    }

    fn reached(program: &Program, target: NodeId) -> Option<Vec<bool>> {
        let mut reached = vec![false; program.nodes().len()];
        *reached.get_mut(target as usize)? = true;
        for id in (0..=target).rev() {
            if reached.get(id as usize) != Some(&true) {
                continue;
            }
            let node = program.node(id);
            if matches!(node, Node::Interpolated { .. } | Node::Slice { .. }) {
                return None;
            }
            node.visit_inputs(&mut |dep| {
                if let Some(reached) = reached.get_mut(dep as usize) {
                    *reached = true;
                }
            });
        }
        Some(reached)
    }

    pub fn first_air_row(
        &self,
        program: &Program,
        cells: &CellBounds,
        ws: &mut Workspace,
        lattice: &SampleGrid,
        hint: Option<i32>,
        seeds: &mut ColumnSeeds,
    ) -> i32 {
        let size = lattice.size();
        let top = size.y - 1;
        let plane = SampleGrid::new(
            UVec3::new(size.x as u32, 1, size.z as u32),
            lattice.min_block(),
            lattice.step(),
        );
        seeds.fill(self.key, program, ws, plane, self.gather.as_ref());

        let mut is_air =
            |bottom: i32| self.band_is_air(program, cells, lattice, &plane, bottom, seeds);
        let (mut low, mut high) = (0, top);
        if let Some(hint) = hint.map(|hint| hint.clamp(0, top)) {
            let mut step = 1;
            if is_air(hint) {
                high = hint;
                while low < high {
                    let probe = high.saturating_sub(step).max(low);
                    if !is_air(probe) {
                        low = probe + 1;
                        break;
                    }
                    high = probe;
                    step = step.saturating_mul(2);
                }
            } else {
                low = (hint + 1).min(high);
                while low < high {
                    let probe = low.saturating_add(step - 1).min(high);
                    if is_air(probe) {
                        high = probe;
                        break;
                    }
                    low = probe + 1;
                    step = step.saturating_mul(2);
                }
            }
        }
        while low < high {
            let middle = low + (high - low) / 2;
            if is_air(middle) {
                high = middle;
            } else {
                low = middle + 1;
            }
        }
        low
    }

    pub fn fill_inputs(
        &self,
        program: &Program,
        ws: &mut Workspace,
        seeds: &ColumnSeeds,
        lattice: &mut CellLattice,
    ) -> bool {
        seeds.fill_inputs(self.key, program, ws, &self.seeded, lattice)
    }

    #[cfg(feature = "jit")]
    pub(crate) fn copy_row(
        &self,
        seeds: &ColumnSeeds,
        node: NodeId,
        volume: &SampleGrid,
        row: &mut [f32],
    ) -> Option<()> {
        let k = self.gather.as_ref()?.position(node)?;
        seeds.copy_row(self.key, k, volume, row)
    }

    #[inline]
    fn band_is_air(
        &self,
        program: &Program,
        cells: &CellBounds,
        lattice: &SampleGrid,
        plane: &SampleGrid,
        bottom: i32,
        seeds: &mut ColumnSeeds,
    ) -> bool {
        let size = lattice.size();
        let (low, high) = (lattice.block_y(bottom), lattice.block_y(size.y - 1));
        seeds.next_band();
        for cell_z in 0..size.z - 1 {
            for cell_x in 0..size.x - 1 {
                let mut hull = Interval::NAI;
                for (dx, dz) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                    let (x, z) = (cell_x + dx, cell_z + dz);
                    let min = IVec3::new(lattice.block_x(x), low, lattice.block_z(z));
                    let max = IVec3::new(min.x, high, min.z);
                    let at = plane.index_unchecked(x, 0, z);
                    let Some(column) = self.column(program, seeds, at, min, max) else {
                        return false;
                    };
                    hull = hull.union(column);
                }
                let min = IVec3::new(lattice.block_x(cell_x), low, lattice.block_z(cell_z));
                let max = IVec3::new(
                    lattice.block_x(cell_x + 1) - 1,
                    high - 1,
                    lattice.block_z(cell_z + 1) - 1,
                );
                if !cells
                    .chain_over(
                        program,
                        interpolation_hull(hull, lattice.step_block().y),
                        min,
                        max,
                    )
                    .is_some_and(|bound| bound.max() < -CELL_BOUNDS_SLACK)
                {
                    return false;
                }
            }
        }
        true
    }

    fn column(
        &self,
        program: &Program,
        seeds: &mut ColumnSeeds,
        at: usize,
        min: IVec3,
        max: IVec3,
    ) -> Option<Interval> {
        seeds.column(
            at,
            self.target,
            &self.lifetimes,
            |id, done| next_input(program.node(id), done),
            |id, done| {
                let at = |dep: NodeId| done.get(dep).unwrap_or(Interval::INFINITE);
                term_bound(program.node(id), min, max, at)
            },
        )
    }
}

#[inline]
fn next_input(node: &Node, done: &DoneIntervals<'_>) -> Option<NodeId> {
    let value = |id: NodeId| done.get(id).unwrap_or(Interval::INFINITE);
    let pending = |id: NodeId| done.get(id).is_none();
    match *node {
        Node::RangeChoice {
            input,
            min_inclusive,
            max_exclusive,
            when_in,
            when_out,
        } => {
            if pending(input) {
                return Some(input);
            }
            let input = value(input);
            let only_in = input.min() >= min_inclusive && input.max() < max_exclusive;
            let only_out = input.max() < min_inclusive || input.min() >= max_exclusive;
            [(when_in, !only_out), (when_out, !only_in)]
                .into_iter()
                .find(|&(arm, wanted)| wanted && pending(arm))
                .map(|(arm, _)| arm)
        }
        Node::IntervalSelect {
            input,
            ref thresholds,
            ref arms,
        } => {
            if pending(input) {
                return Some(input);
            }
            let input = value(input);
            let last = arms.len().saturating_sub(1);
            let position = |bound: f32| thresholds.iter().position(|&t| bound < t).unwrap_or(last);
            arms.get(position(input.min())..=position(input.max()))
                .unwrap_or_default()
                .iter()
                .copied()
                .find(|&arm| pending(arm))
        }
        _ => {
            let mut next = None;
            node.visit_inputs(&mut |dep| {
                if next.is_none() && pending(dep) {
                    next = Some(dep);
                }
            });
            next
        }
    }
}

fn term_bound(
    node: &Node,
    min: IVec3,
    max: IVec3,
    at: impl Fn(NodeId) -> Interval,
) -> Option<Interval> {
    let bound = node_bounds(node, Bounds::Cell { min, max }, &at)
        .or_else(|| node_bounds(node, Bounds::Declared, &at))?;
    (!bound.is_nai()).then_some(bound)
}

#[cfg(test)]
mod tests {
    use super::*;
    use mcrs_minecraft_core::Axis;
    use mcrs_minecraft_noise::sample_grid::GridStep;
    use mcrs_minecraft_noise::strata::ALL_AXES;
    use mcrs_minecraft_numeric::Divisor;
    use mcrs_minecraft_worldgen_density::density_node::BinaryOp;
    use mcrs_minecraft_worldgen_density::gradient::GradientParams;
    use mcrs_minecraft_worldgen_density_function::Tiling;

    #[test]
    fn a_top_surface_probe_is_not_bounded_by_the_band_of_its_upper_bound() {
        let nodes = vec![
            Node::Constant(1.0),
            Node::Gradient(
                GradientParams::new(Axis::Y, Tiling::ClampToEdge, 0.0, 16.0, 16.0, 0.0).unwrap(),
            ),
            Node::FindTopSurface {
                density: 0,
                upper_bound: 1,
                lower_bound: -64,
                cell_height: Divisor::positive(8).unwrap(),
                hoisted: Box::new([]),
            },
            Node::Constant(-8.0),
            Node::Binary {
                op: BinaryOp::Add,
                a: 2,
                b: 3,
            },
            Node::Interpolated {
                input: 4,
                cell_xz: Divisor::positive(4).unwrap(),
                cell_y: Divisor::positive(8).unwrap(),
                cell: 0,
            },
        ];
        let axes = vec![NO_AXES, AXIS_Y, NO_AXES, NO_AXES, NO_AXES, ALL_AXES];
        let mut program = Program::new(
            nodes,
            axes,
            vec![Interval::INFINITE; 6],
            vec![5],
            Vec::new(),
        )
        .expect("one axis set and one range per node");
        let cells = CellBounds::new(&program, 5);
        let lattice = SampleGrid::new(
            UVec3::new(2, 5, 2),
            IVec3::ZERO,
            GridStep::of(IVec3::new(4, 8, 4)).unwrap(),
        );
        let top = lattice.size().y - 1;
        let first_air = cells
            .chain_input()
            .and_then(|input| {
                let key = RouterKey::new(0);
                ColumnBound::new(&mut program, key, input, &cells).unwrap()
            })
            .map_or(top, |bound| {
                bound.first_air_row(
                    &program,
                    &cells,
                    &mut Workspace::new(),
                    &lattice,
                    None,
                    &mut ColumnSeeds::default(),
                )
            });
        assert_eq!(
            first_air, top,
            "the probe reads its upper bound at y = 0, so every row holds density 8"
        );
    }
}
