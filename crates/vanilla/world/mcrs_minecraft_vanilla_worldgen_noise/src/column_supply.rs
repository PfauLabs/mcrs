use std::mem;
use std::time::{Duration, Instant};

use tracing::{Level, debug};

const REPORT_EVERY: Duration = Duration::from_secs(1);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TaskKind {
    Plan,
    Fill,
    Run,
    Merge,
    Pack,
}

impl TaskKind {
    const COUNT: usize = 5;

    fn index(self) -> usize {
        self as usize
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct TaskTally {
    spawned: u64,
    work: Duration,
}

pub(crate) struct DispatchEnd {
    pub(crate) ready: usize,
    pub(crate) queued: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Window {
    Open,
    Idle,
}

pub(crate) struct Gauges {
    pub(crate) workers: usize,
    pub(crate) in_flight: usize,
    pub(crate) queued: usize,
    pub(crate) ready: usize,
    pub(crate) plan_jobs: usize,
    pub(crate) parked: usize,
    pub(crate) staged: usize,
    pub(crate) staged_bytes: usize,
}

#[derive(Debug, Default)]
pub(crate) struct ColumnSupply {
    dimension: String,
    since: Option<Instant>,
    busy: Duration,
    receive: Duration,
    dispatch: Duration,
    finish: Duration,
    passes: u64,
    ready_max: usize,
    queued_max: usize,
    tasks: [TaskTally; TaskKind::COUNT],
    fill_columns: u64,
    fill_columns_max: usize,
    refills: u64,
    evicted: u64,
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

    pub(crate) fn received(&mut self, elapsed: Duration) {
        self.receive = self.receive.saturating_add(elapsed);
    }

    pub(crate) fn finished(&mut self, elapsed: Duration) {
        self.finish = self.finish.saturating_add(elapsed);
    }

    pub(crate) fn dispatched(&mut self, started: Instant, ended: Instant, end: &DispatchEnd) {
        self.dispatch = self
            .dispatch
            .saturating_add(ended.saturating_duration_since(started));
        self.passes = self.passes.saturating_add(1);
        self.ready_max = self.ready_max.max(end.ready);
        self.queued_max = self.queued_max.max(end.queued);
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

    pub(crate) fn refilled(&mut self) {
        self.refills = self.refills.saturating_add(1);
    }

    pub(crate) fn evicted(&mut self) {
        self.evicted = self.evicted.saturating_add(1);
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
        if !self.is_quiet() {
            let interval = now.saturating_duration_since(since);
            if window == Window::Open && interval < REPORT_EVERY {
                return;
            }
            if tracing::enabled!(target: "column_supply", Level::DEBUG) {
                self.report(interval, &gauges());
            }
        }
        *self = Self {
            dimension: mem::take(&mut self.dimension),
            ..Self::default()
        };
    }

    fn is_quiet(&self) -> bool {
        self.finish.is_zero()
            && self
                .tasks
                .iter()
                .all(|tally| tally.spawned == 0 && tally.work.is_zero())
    }

    fn tally(&self, kind: TaskKind) -> TaskTally {
        self.tasks.get(kind.index()).copied().unwrap_or_default()
    }

    fn report(&self, interval: Duration, gauges: &Gauges) {
        let [plan, fill, run, merge, pack] = [
            TaskKind::Plan,
            TaskKind::Fill,
            TaskKind::Run,
            TaskKind::Merge,
            TaskKind::Pack,
        ]
        .map(|kind| self.tally(kind));
        debug!(
            target: "column_supply",
            dimension = %self.dimension,
            interval_us = micros(interval),
            busy_us = micros(self.busy),
            receive_us = micros(self.receive),
            finish_us = micros(self.finish),
            dispatch_us = micros(self.dispatch),
            passes = self.passes,
            workers = gauges.workers,
            plan_tasks = plan.spawned,
            plan_work_us = micros(plan.work),
            fill_tasks = fill.spawned,
            fill_columns = self.fill_columns,
            fill_columns_max = self.fill_columns_max,
            refills = self.refills,
            evicted = self.evicted,
            fill_work_us = micros(fill.work),
            run_tasks = run.spawned,
            run_work_us = micros(run.work),
            merge_tasks = merge.spawned,
            merge_work_us = micros(merge.work),
            pack_tasks = pack.spawned,
            pack_work_us = micros(pack.work),
            in_flight = gauges.in_flight,
            queued = gauges.queued,
            queued_max = self.queued_max,
            ready = gauges.ready,
            ready_max = self.ready_max,
            plan_jobs = gauges.plan_jobs,
            parked = gauges.parked,
            staged = gauges.staged,
            staged_bytes = gauges.staged_bytes,
            "generator"
        );
    }
}
