use std::time::Duration;

use bevy_ecs::prelude::{Res, ResMut, Resource};
use bevy_platform::time::Instant;

use mcrs_voxel::ColumnPos;
use rustc_hash::FxHashMap;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum ColumnStage {
    Ticketed,
    Spawned,
    Queued,
    Generating,
    Filled,
    Ran,
    Merged,
    Loaded,
    Ready,
    Sent,
    Received,
    Meshed,
}

impl ColumnStage {
    pub const ALL: [ColumnStage; 12] = [
        ColumnStage::Ticketed,
        ColumnStage::Spawned,
        ColumnStage::Queued,
        ColumnStage::Generating,
        ColumnStage::Filled,
        ColumnStage::Ran,
        ColumnStage::Merged,
        ColumnStage::Loaded,
        ColumnStage::Ready,
        ColumnStage::Sent,
        ColumnStage::Received,
        ColumnStage::Meshed,
    ];

    pub fn label(self) -> &'static str {
        match self {
            ColumnStage::Ticketed => "ticket",
            ColumnStage::Spawned => "spawn",
            ColumnStage::Queued => "queue",
            ColumnStage::Generating => "gen",
            ColumnStage::Filled => "fill",
            ColumnStage::Ran => "run",
            ColumnStage::Merged => "merge",
            ColumnStage::Loaded => "load",
            ColumnStage::Ready => "ready",
            ColumnStage::Sent => "sent",
            ColumnStage::Received => "recv",
            ColumnStage::Meshed => "mesh",
        }
    }
}

pub const STAGES: usize = ColumnStage::ALL.len();

#[derive(Clone, Copy)]
struct Trace {
    stage: ColumnStage,
    entered: Instant,
    first: Instant,
    sent_after: Option<Duration>,
    reached: [Option<Duration>; STAGES],
}

pub struct ColumnSample {
    pub pos: ColumnPos,
    pub stage: ColumnStage,
    pub in_stage: Duration,
    pub age: Duration,
    pub sent_after: Option<Duration>,
    pub reached: [Option<Duration>; STAGES],
}

impl ColumnSample {
    pub fn hop(&self, stage: ColumnStage) -> Option<Duration> {
        let at = (*self.reached.get(stage as usize)?)?;
        let before = self
            .reached
            .iter()
            .take(stage as usize)
            .rev()
            .find_map(|earlier| *earlier)
            .unwrap_or(Duration::ZERO);
        Some(at.saturating_sub(before))
    }
}

#[derive(Clone, Copy, Debug)]
pub enum TraceEvent {
    Mark {
        pos: ColumnPos,
        stage: ColumnStage,
        at: Instant,
    },
    Forget(ColumnPos),
}

impl TraceEvent {
    pub fn mark(pos: ColumnPos, stage: ColumnStage, at: Instant) -> Self {
        Self::Mark { pos, stage, at }
    }
}

#[derive(Resource, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum ColumnTracing {
    #[default]
    Off,
    On,
}

const CAPACITY: usize = 1 << 16;
const PENDING_BATCHES: usize = 1 << 10;

#[derive(Default)]
pub struct ColumnTraces(FxHashMap<ColumnPos, Trace>);

impl ColumnTraces {
    pub fn apply(&mut self, event: TraceEvent) {
        match event {
            TraceEvent::Mark { pos, stage, at } => self.mark(pos, stage, at),
            TraceEvent::Forget(pos) => {
                self.0.remove(&pos);
            }
        }
    }

    fn mark(&mut self, pos: ColumnPos, stage: ColumnStage, now: Instant) {
        if let Some(trace) = self.0.get_mut(&pos) {
            if stage <= trace.stage {
                return;
            }
            trace.stage = stage;
            trace.entered = now;
            if let Some(reached) = trace.reached.get_mut(stage as usize) {
                *reached = Some(now - trace.first);
            }
            if stage == ColumnStage::Sent {
                trace.sent_after = Some(now - trace.first);
            }
        } else {
            if self.0.len() >= CAPACITY {
                self.0.clear();
            }
            let mut reached = [None; STAGES];
            if let Some(entered) = reached.get_mut(stage as usize) {
                *entered = Some(Duration::ZERO);
            }
            self.0.insert(
                pos,
                Trace {
                    stage,
                    entered: now,
                    first: now,
                    sent_after: None,
                    reached,
                },
            );
        }
    }

    pub fn snapshot(&self, out: &mut Vec<ColumnSample>, now: Instant) {
        out.clear();
        out.extend(self.0.iter().map(|(pos, trace)| ColumnSample {
            pos: *pos,
            stage: trace.stage,
            in_stage: now - trace.entered,
            age: now - trace.first,
            sent_after: trace.sent_after,
            reached: trace.reached,
        }));
    }
}

#[derive(Resource, Clone)]
pub struct ColumnTraceLog {
    sender: flume::Sender<TraceEvent>,
    receiver: flume::Receiver<TraceEvent>,
}

impl Default for ColumnTraceLog {
    fn default() -> Self {
        let (sender, receiver) = flume::bounded(PENDING_BATCHES);
        Self { sender, receiver }
    }
}

impl ColumnTraceLog {
    pub fn drain(&self) -> impl Iterator<Item = TraceEvent> + '_ {
        self.receiver.try_iter()
    }

    fn record(&self, event: TraceEvent) {
        let _ = self.sender.send(event);
    }
}

pub fn mark(log: Option<&ColumnTraceLog>, pos: ColumnPos, stage: ColumnStage) {
    if let Some(log) = log {
        log.record(TraceEvent::mark(pos, stage, Instant::now()));
    }
}

pub fn forget(log: Option<&ColumnTraceLog>, pos: ColumnPos) {
    if let Some(log) = log {
        log.record(TraceEvent::Forget(pos));
    }
}

pub struct DimensionTraces {
    pub dimension: String,
    pub events: Vec<TraceEvent>,
}

#[derive(Resource, Clone)]
pub struct ColumnTraceSender(flume::Sender<DimensionTraces>);

impl ColumnTraceSender {
    pub fn send(&self, dimension: &str, events: Vec<TraceEvent>) {
        let _ = self.0.try_send(DimensionTraces {
            dimension: dimension.to_owned(),
            events,
        });
    }
}

#[derive(Resource)]
pub struct ColumnTraceReceiver(flume::Receiver<DimensionTraces>);

#[must_use]
pub fn column_trace_channel() -> (ColumnTraceSender, ColumnTraceReceiver) {
    let (sender, receiver) = flume::bounded(PENDING_BATCHES);
    (ColumnTraceSender(sender), ColumnTraceReceiver(receiver))
}

#[derive(Resource, Default)]
pub struct ColumnTraceBook(FxHashMap<String, ColumnTraces>);

impl ColumnTraceBook {
    pub fn record(&mut self, dimension: &str, events: impl IntoIterator<Item = TraceEvent>) {
        let mut events = events.into_iter().peekable();
        if events.peek().is_none() {
            return;
        }
        let traces = match self.0.get_mut(dimension) {
            Some(traces) => traces,
            None => self.0.entry(dimension.to_owned()).or_default(),
        };
        events.for_each(|event| traces.apply(event));
    }

    pub fn snapshot(&self, dimension: &str, out: &mut Vec<ColumnSample>, now: Instant) {
        match self.0.get(dimension) {
            Some(traces) => traces.snapshot(out, now),
            None => out.clear(),
        }
    }
}

#[cfg_attr(mcrs_lint, mcrs::event_condition)]
pub fn column_traces_received(receiver: Option<Res<ColumnTraceReceiver>>) -> bool {
    receiver.is_some_and(|receiver| !receiver.0.is_empty())
}

pub fn receive_column_traces(
    receiver: Res<ColumnTraceReceiver>,
    mut book: ResMut<ColumnTraceBook>,
) {
    for traces in receiver.0.try_iter() {
        book.record(&traces.dimension, traces.events);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mark_advances_but_never_rewinds() {
        let pos = ColumnPos::new(3, -4);
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let mut traces = ColumnTraces::default();
        for event in [
            TraceEvent::Mark {
                pos,
                stage: ColumnStage::Ticketed,
                at: at(0),
            },
            TraceEvent::Mark {
                pos,
                stage: ColumnStage::Loaded,
                at: at(5),
            },
            TraceEvent::Mark {
                pos,
                stage: ColumnStage::Queued,
                at: at(7),
            },
            TraceEvent::Mark {
                pos,
                stage: ColumnStage::Sent,
                at: at(9),
            },
        ] {
            traces.apply(event);
        }

        let mut out = Vec::new();
        traces.snapshot(&mut out, at(10));
        let [sample] = out.as_slice() else {
            panic!("one column traced, got {}", out.len());
        };
        assert_eq!(sample.stage, ColumnStage::Sent);
        assert_eq!(sample.sent_after, Some(Duration::from_millis(9)));
        assert_eq!(
            sample.reached[ColumnStage::Queued as usize],
            None,
            "a rewind is ignored"
        );

        traces.apply(TraceEvent::Forget(pos));
        traces.snapshot(&mut out, at(11));
        assert!(out.is_empty());
    }

    #[test]
    fn each_dimension_keeps_its_own_trace() {
        let mut book = ColumnTraceBook::default();
        let pos = ColumnPos::new(0, 0);
        book.record(
            "minecraft:overworld",
            [TraceEvent::mark(pos, ColumnStage::Sent, Instant::now())],
        );

        let mut out = Vec::new();
        book.snapshot("minecraft:the_nether", &mut out, Instant::now());
        assert!(out.is_empty(), "the same column elsewhere is untraced");
        book.snapshot("minecraft:overworld", &mut out, Instant::now());
        assert_eq!(out.len(), 1);
    }
}
