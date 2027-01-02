use crate::cell_lattice::CellLattice;
use glam::IVec3;
use mcrs_minecraft_noise::interval::Interval;
use mcrs_minecraft_noise::sample_grid::{GridStep, SampleGrid};
use mcrs_minecraft_worldgen_density::bounds::{Bounds, node_bounds};
use mcrs_minecraft_worldgen_density::density_node::{BinaryOp, Node, NodeId, UnaryOp};
use mcrs_minecraft_worldgen_density::program::{Gather, Program, SeededPlan, Workspace};
use mcrs_minecraft_worldgen_density::program_error::ScheduleError;
#[cfg(feature = "jit")]
use mcrs_minecraft_worldgen_density_jit::CellJit;
#[cfg(feature = "jit")]
use mcrs_minecraft_worldgen_density_jit_emit::CellGeometry;

const DEFAULT_CELL: GridStep = GridStep::of(IVec3::new(4, 8, 4)).unwrap();

pub const CELL_BOUNDS_SLACK: f32 = 1e-5;

struct ChainLink {
    node: NodeId,
    operand: NodeId,
    sibling: Interval,
}

struct UpperChain {
    wrapper: usize,
    links: Box<[ChainLink]>,
}

pub struct CellBounds {
    chain: Option<UpperChain>,
    inputs: Box<[NodeId]>,
    wrappers: Box<[NodeId]>,
    terms: Box<[NodeId]>,
    slot: Box<[u32]>,
    root: NodeId,
    cell_size: Option<GridStep>,
    boundable: bool,
}

const NO_SLOT: u32 = u32::MAX;

impl CellBounds {
    pub(crate) fn new(program: &Program, root: NodeId) -> Self {
        let is_wrapper = |id: NodeId| matches!(program.node(id), Node::Interpolated { .. });

        let mut reached = vec![false; program.nodes().len()];
        let mut pending = Vec::new();
        if let Some(reached) = reached.get_mut(root as usize) {
            *reached = true;
            pending.push(root);
        }
        while let Some(id) = pending.pop() {
            if is_wrapper(id) {
                continue;
            }
            program.node(id).visit_inputs(&mut |dep| {
                if let Some(reached @ false) = reached.get_mut(dep as usize) {
                    *reached = true;
                    pending.push(dep);
                }
            });
        }

        let terms: Vec<NodeId> = (0..program.nodes().len() as NodeId)
            .zip(&reached)
            .filter_map(|(id, &reached)| reached.then_some(id))
            .collect();
        let wrappers: Vec<NodeId> = terms.iter().copied().filter(|&id| is_wrapper(id)).collect();
        let inputs: Vec<NodeId> = wrappers
            .iter()
            .filter_map(|&id| match program.node(id) {
                Node::Interpolated { input, .. } => Some(*input),
                _ => None,
            })
            .collect();

        let mut geometries = wrappers.iter().filter_map(|&id| match program.node(id) {
            Node::Interpolated {
                cell_xz, cell_y, ..
            } => Some(GridStep {
                x: *cell_xz,
                y: *cell_y,
                z: *cell_xz,
            }),
            _ => None,
        });
        let first = geometries.next();
        let cell_size = geometries
            .all(|g| Some(g) == first)
            .then(|| first.unwrap_or(DEFAULT_CELL));

        let mut slot = vec![NO_SLOT; program.nodes().len()];
        for (index, &id) in terms.iter().enumerate() {
            if let Some(slot) = slot.get_mut(id as usize) {
                *slot = index as u32;
            }
        }

        let mut bounds = Self {
            chain: upper_chain(program, root, &wrappers),
            inputs: inputs.into_boxed_slice(),
            wrappers: wrappers.into_boxed_slice(),
            terms: terms.into_boxed_slice(),
            slot: slot.into_boxed_slice(),
            root,
            cell_size,
            boundable: true,
        };
        let probe = vec![Interval::exact(0.0); bounds.wrappers.len()];
        bounds.boundable = bounds
            .eval(program, &probe, IVec3::ZERO, IVec3::ZERO, &mut Vec::new())
            .is_some();
        bounds
    }

    #[inline]
    pub fn cell_size(&self) -> Option<GridStep> {
        self.cell_size
    }

    #[must_use]
    pub fn same_inputs(&self, other: &CellBounds) -> bool {
        self.inputs == other.inputs
    }

    pub fn unbounded_corners(&self, corners: &mut Vec<Interval>) {
        corners.clear();
        corners.resize(self.wrappers.len(), Interval::INFINITE);
    }

    pub(crate) fn chain_bound(
        &self,
        program: &Program,
        lattice: &CellLattice,
        at: IVec3,
        min: IVec3,
        max: IVec3,
    ) -> Option<Interval> {
        let chain = self.chain.as_ref()?;
        self.chain_over(program, lattice.row_hull(chain.wrapper, at)?, min, max)
    }

    pub(crate) fn seeded_plans(
        &self,
        program: &mut Program,
        frontier: &Gather,
    ) -> Result<Vec<SeededPlan>, ScheduleError> {
        self.inputs
            .iter()
            .map(|&input| program.seeded_plan(input, frontier))
            .collect()
    }

    pub(crate) fn reset_lattice(&self, lattice: &mut CellLattice, volume: &SampleGrid) {
        lattice.reset(volume, self.inputs.len());
    }

    pub(crate) fn fill_inputs(
        &self,
        program: &Program,
        ws: &mut Workspace,
        lattice: &mut CellLattice,
    ) {
        lattice.fill_rows(self.inputs.iter(), |&input, volume, row| {
            program.fill_node(ws, volume, input, row);
            true
        });
    }

    #[cfg(feature = "jit")]
    pub(crate) fn compile_jit(
        &self,
        program: &mut Program,
        geometry: CellGeometry,
    ) -> Option<CellJit> {
        CellJit::compile(program, &self.inputs, geometry)
    }

    pub(crate) fn pin(&self, program: &Program, ws: &mut Workspace, lattice: &CellLattice) {
        lattice.pin(
            ws,
            self.wrappers
                .iter()
                .map(|&wrapper| match program.node(wrapper) {
                    Node::Interpolated { cell, .. } => Some(*cell),
                    _ => None,
                }),
        );
    }

    pub(crate) fn chain_input(&self) -> Option<NodeId> {
        let chain = self.chain.as_ref()?;
        self.inputs.get(chain.wrapper).copied()
    }

    pub(crate) fn chain_over(
        &self,
        program: &Program,
        wrapper: Interval,
        min: IVec3,
        max: IVec3,
    ) -> Option<Interval> {
        let chain = self.chain.as_ref()?;
        let mut bound = wrapper;
        for link in &chain.links {
            bound = node_bounds(program.node(link.node), Bounds::Cell { min, max }, |dep| {
                if dep == link.operand {
                    bound
                } else {
                    link.sibling
                }
            })?;
        }
        Some(bound)
    }

    pub(crate) fn eval(
        &self,
        program: &Program,
        corners: &[Interval],
        min: IVec3,
        max: IVec3,
        values: &mut Vec<Interval>,
    ) -> Option<Interval> {
        if !self.boundable {
            return None;
        }
        if corners.len() != self.wrappers.len() {
            return None;
        }
        values.clear();
        values.resize(self.terms.len(), Interval::NAI);
        let slot = |id: NodeId| {
            self.slot
                .get(id as usize)
                .map_or(usize::MAX, |&s| s as usize)
        };
        for (&id, &corner) in self.wrappers.iter().zip(corners) {
            if let Some(value) = values.get_mut(slot(id)) {
                *value = corner;
            }
        }
        for &id in &self.terms {
            let node = program.node(id);
            if matches!(node, Node::Interpolated { .. }) {
                continue;
            }
            let bound = node_bounds(node, Bounds::Cell { min, max }, |dep| {
                values.get(slot(dep)).copied().unwrap_or(Interval::NAI)
            })?;
            if let Some(value) = values.get_mut(slot(id)) {
                *value = bound;
            }
        }
        values.get(slot(self.root)).copied()
    }
}

fn upper_chain(program: &Program, root: NodeId, wrappers: &[NodeId]) -> Option<UpperChain> {
    let mut links = Vec::new();
    let mut id = root;
    for _ in 0..program.nodes().len() {
        if let Some(wrapper) = wrappers.iter().position(|&w| w == id) {
            links.reverse();
            return Some(UpperChain {
                wrapper,
                links: links.into_boxed_slice(),
            });
        }
        let link = chain_link(program, id)?;
        id = link.operand;
        links.push(link);
    }
    None
}

fn chain_link(program: &Program, node: NodeId) -> Option<ChainLink> {
    let constant = |id: NodeId| match program.node(id) {
        Node::Constant(value) if !value.is_nan() => Some(Interval::exact(*value)),
        _ => None,
    };
    let (operand, sibling) = match *program.node(node) {
        Node::Binary {
            op: BinaryOp::Min,
            a,
            ..
        } => (a, Interval::INFINITE),
        Node::Binary {
            op: BinaryOp::Add,
            a,
            b,
        } => match (constant(a), constant(b)) {
            (_, Some(sibling)) => (a, sibling),
            (Some(sibling), None) => (b, sibling),
            (None, None) => return None,
        },
        Node::Unary {
            op: UnaryOp::Squeeze,
            input,
        } => (input, Interval::NAI),
        Node::Affine { input, scale, .. } if scale > 0.0 && scale.is_finite() => {
            (input, Interval::NAI)
        }
        _ => return None,
    };
    Some(ChainLink {
        node,
        operand,
        sibling,
    })
}
