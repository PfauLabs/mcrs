use std::mem;
use std::time::{Duration, Instant};

use tracing::info;

const REPORT_EVERY: Duration = Duration::from_secs(1);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TaskKind {
    Plan,
    Fill,
    Run,
    Merge,
}

impl TaskKind {
    const COUNT: usize = 4;

    fn index(self) -> usize {
        self as usize
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct TaskTally {
    spawned: u64,
    work: Duration,
}

pub(crate) struct PassEnd {
    pub(crate) budget: usize,
    pub(crate) remaining: usize,
    pub(crate) waiting: usize,
    pub(crate) parked: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Window {
    Open,
    Idle,
}

pub(crate) struct Gauges {
    pub(crate) workers: usize,
    pub(crate) slots: usize,
    pub(crate) in_flight: usize,
    pub(crate) parked: usize,
    pub(crate) fresh: usize,
    pub(crate) touched: usize,
    pub(crate) forgotten: usize,
    pub(crate) climbed: usize,
    pub(crate) staged: usize,
    pub(crate) staged_bytes: usize,
}

#[derive(Debug, Default)]
pub(crate) struct ColumnSupply {
    dimension: String,
    since: Option<Instant>,
    busy: Duration,
    dispatch: Duration,
    pack: Duration,
    finish: Duration,
    passes: u64,
    full_passes: u64,
    full_since: Option<Instant>,
    full: Duration,
    parked_at_full: u64,
    spent_passes: u64,
    waiting_max: usize,
    parked_at_full_max: usize,
    packed: u64,
    tasks: [TaskTally; TaskKind::COUNT],
    fill_columns: u64,
    fill_columns_max: usize,
}

fn micros(duration: Duration) -> u64 {
    u64::try_from(duration.as_micros()).unwrap_or(u64::MAX)
}

impl ColumnSupply {
    pub(crate) fn name(&mut self, dimension: String) {
        self.dimension = dimension;
    }

    pub(crate) fn busy(&mut self, started: Instant, ended: Instant) {
        self.since.get_or_insert(started);
        self.busy = self
            .busy
            .saturating_add(ended.saturating_duration_since(started));
    }

    pub(crate) fn finished(&mut self, elapsed: Duration) {
        self.finish = self.finish.saturating_add(elapsed);
    }

    pub(crate) fn dispatched(&mut self, started: Instant, ended: Instant, pass: &PassEnd) {
        self.dispatch = self
            .dispatch
            .saturating_add(ended.saturating_duration_since(started));
        self.passes = self.passes.saturating_add(1);
        if pass.budget == 0 {
            self.full_since.get_or_insert(started);
            self.full_passes = self.full_passes.saturating_add(1);
            self.parked_at_full = self
                .parked_at_full
                .saturating_add(u64::try_from(pass.parked).unwrap_or(u64::MAX));
            self.parked_at_full_max = self.parked_at_full_max.max(pass.parked);
            return;
        }
        if let Some(since) = self.full_since.take() {
            self.full = self
                .full
                .saturating_add(started.saturating_duration_since(since));
        }
        if pass.remaining == 0 {
            self.spent_passes = self.spent_passes.saturating_add(1);
            self.waiting_max = self.waiting_max.max(pass.waiting);
        }
    }

    pub(crate) fn packed(&mut self, elapsed: Duration) {
        self.pack = self.pack.saturating_add(elapsed);
        self.packed = self.packed.saturating_add(1);
    }

    pub(crate) fn spawned(&mut self, kind: TaskKind) {
        if let Some(tally) = self.tasks.get_mut(kind.index()) {
            tally.spawned = tally.spawned.saturating_add(1);
        }
    }

    pub(crate) fn spawned_fill(&mut self, columns: usize) {
        self.spawned(TaskKind::Fill);
        self.fill_columns = self
            .fill_columns
            .saturating_add(u64::try_from(columns).unwrap_or(u64::MAX));
        self.fill_columns_max = self.fill_columns_max.max(columns);
    }

    pub(crate) fn worked(&mut self, kind: TaskKind, work: Duration) {
        if let Some(tally) = self.tasks.get_mut(kind.index()) {
            tally.work = tally.work.saturating_add(work);
        }
    }

    pub(crate) fn close(&mut self, now: Instant, window: Window, gauges: impl FnOnce() -> Gauges) {
        let Some(since) = self.since else {
            return;
        };
        let full_since = self.full_since.map(|full_since| {
            self.full = self
                .full
                .saturating_add(now.saturating_duration_since(full_since));
            now
        });
        if !self.is_quiet() {
            let interval = now.saturating_duration_since(since);
            if window == Window::Open && interval < REPORT_EVERY {
                self.full_since = full_since;
                return;
            }
            self.report(interval, &gauges());
        }
        *self = Self {
            dimension: mem::take(&mut self.dimension),
            full_since,
            ..Self::default()
        };
    }

    fn is_quiet(&self) -> bool {
        self.full_passes == 0
            && self.spent_passes == 0
            && self.packed == 0
            && self.finish.is_zero()
            && self
                .tasks
                .iter()
                .all(|tally| tally.spawned == 0 && tally.work.is_zero())
    }

    fn tally(&self, kind: TaskKind) -> TaskTally {
        self.tasks.get(kind.index()).copied().unwrap_or_default()
    }

    fn report(&self, interval: Duration, gauges: &Gauges) {
        let [plan, fill, run, merge] = [
            TaskKind::Plan,
            TaskKind::Fill,
            TaskKind::Run,
            TaskKind::Merge,
        ]
        .map(|kind| self.tally(kind));
        info!(
            target: "column_supply",
            dimension = %self.dimension,
            interval_us = micros(interval),
            busy_us = micros(self.busy),
            dispatch_us = micros(self.dispatch),
            pack_us = micros(self.pack),
            finish_us = micros(self.finish),
            passes = self.passes,
            full_passes = self.full_passes,
            full_us = micros(self.full),
            parked_at_full = self.parked_at_full,
            spent_passes = self.spent_passes,
            waiting_max = self.waiting_max,
            parked_at_full_max = self.parked_at_full_max,
            packed = self.packed,
            workers = gauges.workers,
            plan_tasks = plan.spawned,
            plan_work_us = micros(plan.work),
            fill_tasks = fill.spawned,
            fill_columns = self.fill_columns,
            fill_columns_max = self.fill_columns_max,
            fill_work_us = micros(fill.work),
            run_tasks = run.spawned,
            run_work_us = micros(run.work),
            merge_tasks = merge.spawned,
            merge_work_us = micros(merge.work),
            slots = gauges.slots,
            in_flight = gauges.in_flight,
            parked = gauges.parked,
            fresh = gauges.fresh,
            touched = gauges.touched,
            forgotten = gauges.forgotten,
            climbed = gauges.climbed,
            staged = gauges.staged,
            staged_bytes = gauges.staged_bytes,
            "generator"
        );
    }
}
