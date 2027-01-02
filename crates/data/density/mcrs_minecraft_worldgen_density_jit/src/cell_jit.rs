use crate::cell_kernel::CellKernel;
use crate::jit_buffers::JitBuffers;
use core::num::NonZeroUsize;
use glam::{IVec3, UVec3};
use mcrs_minecraft_noise::sample_grid::SampleGrid;
use mcrs_minecraft_worldgen_density::FAST_PROFILE;
use mcrs_minecraft_worldgen_density::density_node::{Node, NodeId};
use mcrs_minecraft_worldgen_density::program::{Gather, Program, Workspace};
use mcrs_minecraft_worldgen_density_jit_emit::{
    CellGeometry, CellLowering, InputLayout, LANES, NodeGraph, Variation, resolve,
};
use std::collections::HashMap;

pub struct CellJit {
    kernels: Vec<CellKernel>,
    gather: Option<Gather>,
    geometry: CellGeometry,
}

impl CellJit {
    fn xz_nodes(program: &Program, targets: &[NodeId]) -> Vec<NodeId> {
        let mut nodes = Vec::new();
        for &target in targets {
            let graph = NodeGraph::new(program, target);
            for id in graph.nodes() {
                if graph.variation(id) != Variation::Volume {
                    continue;
                }
                graph.node(id).visit_inputs(&mut |input| {
                    let input = resolve(program, input);
                    if graph.variation(input) == Variation::Horizontal
                        && !matches!(program.node(input), Node::Interpolated { .. })
                        && !nodes.contains(&input)
                    {
                        nodes.push(input);
                    }
                });
            }
        }
        nodes
    }

    pub fn compile(
        program: &mut Program,
        targets: &[NodeId],
        geometry: CellGeometry,
    ) -> Option<Self> {
        if !FAST_PROFILE {
            return None;
        }
        let xz_nodes = Self::xz_nodes(program, targets);
        let horizontal: HashMap<NodeId, usize> = xz_nodes
            .iter()
            .enumerate()
            .map(|(slot, &id)| (id, slot))
            .collect();
        let mut kernels = Vec::with_capacity(targets.len());
        for &target in targets {
            let graph = NodeGraph::new(program, target);
            if graph.variation(resolve(program, target)) != Variation::Volume {
                return None;
            }
            let layout = input_layout(&graph, horizontal.clone(), geometry)?;
            let lowered = CellLowering::new(&graph, geometry, &layout)?.compile(target)?;
            let y_inputs = vertical_inputs(&graph, &layout, geometry, lowered.padded_rows)?;
            kernels.push(CellKernel::new(lowered, y_inputs, xz_nodes.len()));
        }
        let gather = if xz_nodes.is_empty() {
            None
        } else {
            Some(program.gather(&xz_nodes).ok()??)
        };
        Some(Self {
            kernels,
            gather,
            geometry,
        })
    }

    #[inline]
    fn first_row(&self, volume: &SampleGrid) -> Option<usize> {
        let size = volume.size();
        let min = volume.min_block();
        let geometry = self.geometry;
        let above = min.y - geometry.min_y;
        let aligned = volume.step() == geometry.step()
            && size.cmpgt(IVec3::ZERO).all()
            && above >= 0
            && above % geometry.cell_y == 0;
        if !aligned {
            return None;
        }
        let first_row = usize::try_from(above / geometry.cell_y).ok()?;
        let end_row = first_row.checked_add(usize::try_from(size.y).ok()?)?;
        self.kernels
            .iter()
            .all(|kernel| kernel.holds(end_row))
            .then_some(first_row)
    }

    pub fn fill(
        &self,
        program: &Program,
        ws: &mut Workspace,
        buffers: &mut JitBuffers,
        volume: &SampleGrid,
        seed: impl Fn(NodeId, &SampleGrid, &mut [f32]) -> Option<()>,
        out: &mut [f32],
    ) -> bool {
        self.try_fill(program, ws, buffers, volume, seed, out)
            .is_some()
    }

    #[inline]
    fn try_fill(
        &self,
        program: &Program,
        ws: &mut Workspace,
        buffers: &mut JitBuffers,
        volume: &SampleGrid,
        seed: impl Fn(NodeId, &SampleGrid, &mut [f32]) -> Option<()>,
        out: &mut [f32],
    ) -> Option<()> {
        let first_row = self.first_row(volume)?;
        let rows = usize::try_from(volume.size().y).ok()?;
        let count = NonZeroUsize::new(volume.point_count())?;
        if out.len() != self.kernels.len().checked_mul(count.get())? {
            return None;
        }
        buffers.place_columns(volume, self.geometry);
        if let Some(gather) = &self.gather {
            buffers.fill_xz(program, ws, gather, seed)?;
        }
        let groups = first_row / LANES..(first_row + rows).checked_next_multiple_of(LANES)? / LANES;
        let mut rest = &mut *out;
        let rows_by_kernel = core::iter::from_fn(|| rest.split_off_mut(..count.get()));
        for (kernel, out) in self.kernels.iter().zip(rows_by_kernel) {
            let padded = buffers.run(kernel, groups.clone())?;
            kernel.copy_rows(padded, volume, first_row, out)?;
        }
        Some(())
    }
}

fn input_layout(
    graph: &NodeGraph<'_>,
    horizontal: HashMap<NodeId, usize>,
    geometry: CellGeometry,
) -> Option<InputLayout> {
    let mut constants = HashMap::new();
    let mut vertical = HashMap::new();
    let mut constant_ids = Vec::new();
    for id in graph.nodes() {
        match graph.variation(id) {
            Variation::Constant => constant_ids.push(id),
            Variation::Vertical => {
                vertical.insert(id, vertical.len());
            }
            Variation::Horizontal | Variation::Volume => {}
        }
    }
    if !constant_ids.is_empty() {
        let point = SampleGrid::point(IVec3::new(0, geometry.min_y, 0));
        let program = graph.program().with_roots(constant_ids.clone()).ok()?;
        let mut ws = Workspace::new();
        for id in constant_ids {
            let mut value = [0.0f32];
            program.fill_node(&mut ws, &point, id, &mut value);
            let [value] = value;
            constants.insert(id, value);
        }
    }
    Some(InputLayout {
        constants,
        vertical,
        horizontal,
    })
}

fn vertical_inputs(
    graph: &NodeGraph<'_>,
    layout: &InputLayout,
    geometry: CellGeometry,
    padded_rows: usize,
) -> Option<Vec<f32>> {
    let mut table = vec![0.0f32; layout.vertical.len() * padded_rows];
    let grid = SampleGrid::new(
        UVec3::new(1, u32::try_from(padded_rows).ok()?, 1),
        IVec3::new(0, geometry.min_y, 0),
        geometry.step(),
    );
    let program = graph
        .program()
        .with_roots(layout.vertical.keys().copied().collect())
        .ok()?;
    let mut ws = Workspace::new();
    for (&id, &slot) in &layout.vertical {
        let row = table.get_mut(slot * padded_rows..(slot + 1) * padded_rows)?;
        program.fill_node(&mut ws, &grid, id, row);
    }
    Some(table)
}
