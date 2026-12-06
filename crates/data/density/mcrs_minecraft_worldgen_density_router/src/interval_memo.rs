use core::mem;
use core::num::NonZeroUsize;
use mcrs_minecraft_noise::interval::Interval;
use mcrs_minecraft_worldgen_density::density_node::NodeId;

#[derive(Clone, Copy)]
pub(crate) enum Lifetime {
    Fixed(Interval),
    Seeded(usize),
    Band,
    Evaluation,
}

#[derive(Clone, Copy)]
pub(crate) struct SeedColumn<'a> {
    values: &'a [f32],
    columns: NonZeroUsize,
    at: usize,
}

impl<'a> SeedColumn<'a> {
    pub(crate) fn new(values: &'a [f32], columns: NonZeroUsize, at: usize) -> Self {
        Self {
            values,
            columns,
            at,
        }
    }

    fn holds_nan(self) -> bool {
        self.values
            .iter()
            .skip(self.at)
            .step_by(self.columns.get())
            .any(|value| value.is_nan())
    }

    fn seed(self, k: usize) -> Interval {
        k.checked_mul(self.columns.get())
            .and_then(|start| start.checked_add(self.at))
            .and_then(|index| self.values.get(index))
            .map_or(Interval::NAI, |&value| Interval::exact(value))
    }
}

pub(crate) struct DoneIntervals<'a> {
    memo: &'a IntervalMemo,
    lifetimes: &'a [Lifetime],
    seeds: SeedColumn<'a>,
}

impl<'a> DoneIntervals<'a> {
    fn new(memo: &'a IntervalMemo, lifetimes: &'a [Lifetime], seeds: SeedColumn<'a>) -> Self {
        Self {
            memo,
            lifetimes,
            seeds,
        }
    }

    #[inline]
    pub(crate) fn get(&self, id: NodeId) -> Option<Interval> {
        self.memo.done(id, self.lifetimes, self.seeds)
    }
}

#[derive(Default)]
pub(crate) struct IntervalMemo {
    values: Vec<Interval>,
    stamps: Vec<u64>,
    stack: Vec<NodeId>,
    epoch: u64,
    band: u64,
}

impl IntervalMemo {
    pub(crate) fn next_band(&mut self) {
        self.epoch = self.epoch.wrapping_add(1);
        self.band = self.epoch;
    }

    #[inline]
    pub(crate) fn evaluate(
        &mut self,
        target: NodeId,
        lifetimes: &[Lifetime],
        seeds: SeedColumn<'_>,
        next_input: impl Fn(NodeId, &DoneIntervals<'_>) -> Option<NodeId>,
        bound: impl Fn(NodeId, &DoneIntervals<'_>) -> Option<Interval>,
    ) -> Option<Interval> {
        if seeds.holds_nan() {
            return None;
        }
        if self.values.len() < lifetimes.len() {
            self.values.resize(lifetimes.len(), Interval::NAI);
            self.stamps.resize(lifetimes.len(), 0);
        }
        self.epoch = self.epoch.wrapping_add(1);
        let mut stack = mem::take(&mut self.stack);
        stack.clear();
        stack.push(target);
        let walked = self.walk(&mut stack, lifetimes, seeds, next_input, bound);
        self.stack = stack;
        walked?;
        let done = DoneIntervals::new(self, lifetimes, seeds);
        Some(done.get(target).unwrap_or(Interval::INFINITE))
    }

    #[inline]
    fn walk(
        &mut self,
        stack: &mut Vec<NodeId>,
        lifetimes: &[Lifetime],
        seeds: SeedColumn<'_>,
        next_input: impl Fn(NodeId, &DoneIntervals<'_>) -> Option<NodeId>,
        bound: impl Fn(NodeId, &DoneIntervals<'_>) -> Option<Interval>,
    ) -> Option<()> {
        while let Some(&id) = stack.last() {
            let done = DoneIntervals::new(self, lifetimes, seeds);
            if done.get(id).is_some() {
                stack.pop();
                continue;
            }
            if let Some(next) = next_input(id, &done) {
                stack.push(next);
                continue;
            }
            let interval = bound(id, &done)?;
            *self.values.get_mut(id as usize)? = interval;
            *self.stamps.get_mut(id as usize)? = self.epoch;
            stack.pop();
        }
        Some(())
    }

    #[inline]
    fn done(&self, id: NodeId, lifetimes: &[Lifetime], seeds: SeedColumn<'_>) -> Option<Interval> {
        let since = match lifetimes.get(id as usize) {
            Some(Lifetime::Fixed(interval)) => return Some(*interval),
            Some(Lifetime::Seeded(k)) => return Some(seeds.seed(*k)),
            Some(Lifetime::Band) => self.band,
            Some(Lifetime::Evaluation) => self.epoch,
            None => return Some(Interval::INFINITE),
        };
        let stamp = self.stamps.get(id as usize).copied()?;
        (stamp >= since).then(|| self.values.get(id as usize).copied())?
    }
}
