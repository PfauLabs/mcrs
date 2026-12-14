use crate::cell_kernel::CellKernel;
use core::num::NonZeroUsize;
use core::ops::Range;
use glam::IVec3;
use mcrs_minecraft_noise::sample_grid::SampleGrid;
use mcrs_minecraft_worldgen_density::density_node::NodeId;
use mcrs_minecraft_worldgen_density::program::{Gather, Program, Workspace};
use mcrs_minecraft_worldgen_density_jit_emit::CellGeometry;

#[derive(Default)]
pub struct JitScratch {
    plane: Option<SampleGrid>,
    xz: Vec<f32>,
    scratch: Vec<f32>,
    out: Vec<f32>,
    column_xz: Vec<f64>,
}

impl JitScratch {
    pub(crate) fn place_columns(&mut self, volume: &SampleGrid, geometry: CellGeometry) {
        let size = volume.size();
        let min = volume.min_block();
        self.plane = Some(SampleGrid::new(
            IVec3::new(size.x, 1, size.z),
            min,
            volume.step_block(),
        ));
        self.xz.clear();
        self.column_xz.clear();
        for z in 0..size.z {
            for x in 0..size.x {
                self.column_xz.push(f64::from(min.x + geometry.cell_xz * x));
                self.column_xz.push(f64::from(min.z + geometry.cell_xz * z));
            }
        }
    }

    #[inline]
    pub(crate) fn fill_xz(
        &mut self,
        program: &Program,
        ws: &mut Workspace,
        gather: &Gather,
        seed: impl Fn(NodeId, &SampleGrid, &mut [f32]) -> Option<()>,
    ) -> Option<()> {
        let plane = self.plane?;
        let columns = NonZeroUsize::new(plane.len())?;
        gather.reset_rows(columns.get(), &mut self.xz);
        #[expect(clippy::disallowed_methods, reason = "the chunk length is NonZero")]
        let rows = self.xz.chunks_exact_mut(columns.get());
        let seeded = gather
            .iter()
            .zip(rows)
            .all(|(node, row)| seed(node, &plane, row).is_some());
        if !seeded {
            program.fill_gathered(ws, &plane, gather, &mut self.xz);
        }
        Some(())
    }

    #[inline]
    pub(crate) fn run(&mut self, kernel: &CellKernel, groups: Range<usize>) -> Option<&[f32]> {
        kernel.call(
            &self.xz,
            &self.column_xz,
            &mut self.scratch,
            &mut self.out,
            groups,
        )
    }
}
