use crate::density_node::NodeId;
use crate::interval_memo::{DoneIntervals, IntervalMemo, Lifetime, SeedColumn};
use crate::program::{Gather, Program, Seed, SeededPlan, Workspace};
use crate::router_key::RouterKey;
use core::num::NonZeroUsize;
use mcrs_minecraft_noise::interval::Interval;
use mcrs_minecraft_noise::sample_grid::SampleGrid;

#[derive(Default)]
pub struct ColumnSeeds {
    owner: Option<RouterKey>,
    plane: Option<SampleGrid>,
    values: Vec<f32>,
    columns: Vec<Interval>,
    memo: IntervalMemo,
}

impl ColumnSeeds {
    pub(crate) fn fill(
        &mut self,
        key: RouterKey,
        program: &Program,
        ws: &mut Workspace,
        plane: SampleGrid,
        gather: Option<&Gather>,
    ) {
        self.owner = Some(key);
        self.columns.clear();
        self.columns.resize(plane.len(), Interval::NAI);
        if let Some(gather) = gather {
            gather.reset_rows(plane.len(), &mut self.values);
            program.fill_gathered(ws, &plane, gather, &mut self.values);
            self.plane = Some(plane);
        } else {
            self.values.clear();
            self.plane = None;
        }
        self.memo.next_band();
    }

    pub(crate) fn next_band(&mut self) {
        self.columns.fill(Interval::NAI);
        self.memo.next_band();
    }

    pub(crate) fn column(
        &mut self,
        at: usize,
        target: NodeId,
        lifetimes: &[Lifetime],
        next_input: impl Fn(NodeId, &DoneIntervals<'_>) -> Option<NodeId>,
        bound: impl Fn(NodeId, &DoneIntervals<'_>) -> Option<Interval>,
    ) -> Option<Interval> {
        let cached = self.columns.get(at).copied()?;
        if !cached.is_nai() {
            return Some(cached);
        }
        let columns = NonZeroUsize::new(self.columns.len())?;
        let seeds = SeedColumn::new(&self.values, columns, at);
        let interval = self
            .memo
            .evaluate(target, lifetimes, seeds, next_input, bound)?;
        *self.columns.get_mut(at)? = interval;
        Some(interval)
    }

    pub(crate) fn fill_inputs(
        &self,
        key: RouterKey,
        program: &Program,
        ws: &mut Workspace,
        seeded: &[SeededPlan],
        volume: &SampleGrid,
        out: &mut [f32],
    ) -> bool {
        if self.owner != Some(key) {
            return false;
        }
        let Some(plane) = self.plane.as_ref().filter(|_| !seeded.is_empty()) else {
            return false;
        };
        let seed = Seed {
            plane,
            values: &self.values,
        };
        let Some(count) = NonZeroUsize::new(volume.len()) else {
            return false;
        };
        Some(out.len()) == seeded.len().checked_mul(count.get())
            && seeded
                .iter()
                .zip(out.chunks_exact_mut(count.get()))
                .all(|(&seeded, row)| program.fill_seeded(ws, volume, seeded, &seed, row))
    }

    #[cfg(feature = "jit")]
    pub(crate) fn copy_row(
        &self,
        key: RouterKey,
        k: usize,
        volume: &SampleGrid,
        row: &mut [f32],
    ) -> Option<()> {
        if self.owner != Some(key) {
            return None;
        }
        let plane = self.plane.as_ref()?;
        let count = plane.len();
        let start = k.checked_mul(count)?;
        let values = self.values.get(start..start.checked_add(count)?)?;
        let size = volume.size();
        let offset = volume.min_block() - plane.min_block();
        let step = plane.step_block();
        if step != volume.step_block()
            || offset.x.checked_rem(step.x)? != 0
            || offset.z.checked_rem(step.z)? != 0
        {
            return None;
        }
        let origin_x = offset.x.checked_div(step.x)?;
        let origin_z = offset.z.checked_div(step.z)?;
        let inside = origin_x >= 0
            && origin_z >= 0
            && origin_x + size.x <= plane.size().x
            && origin_z + size.z <= plane.size().z;
        if !inside {
            return None;
        }
        for z in 0..size.z {
            for x in 0..size.x {
                let index = plane.index_unchecked(origin_x + x, 0, origin_z + z);
                let value = *values.get(index)?;
                if value.is_nan() {
                    return None;
                }
                *row.get_mut(usize::try_from(x + z * size.x).ok()?)? = value;
            }
        }
        Some(())
    }
}
