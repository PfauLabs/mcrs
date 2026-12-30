use std::time::Duration;

use tokio::sync::watch;

use crate::Instant;
use crate::keep_alive::{Answer, Challenge};
use crate::session_end::EndReason;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Traffic {
    pub received_bytes: u64,
    pub received_frames: u64,
    pub sent_bytes: u64,
    pub sent_frames: u64,
    pub framing: Duration,
    pub pooled_batches: u64,
    pub pooled_bytes: u64,
    pub pool_wait: Duration,
    pub writer_bytes: u64,
}

impl Traffic {
    pub fn add(&mut self, other: Self) {
        self.received_bytes = self.received_bytes.saturating_add(other.received_bytes);
        self.received_frames = self.received_frames.saturating_add(other.received_frames);
        self.sent_bytes = self.sent_bytes.saturating_add(other.sent_bytes);
        self.sent_frames = self.sent_frames.saturating_add(other.sent_frames);
        self.framing = self.framing.saturating_add(other.framing);
        self.pooled_batches = self.pooled_batches.saturating_add(other.pooled_batches);
        self.pooled_bytes = self.pooled_bytes.saturating_add(other.pooled_bytes);
        self.pool_wait = self.pool_wait.saturating_add(other.pool_wait);
        self.writer_bytes = self.writer_bytes.saturating_add(other.writer_bytes);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "bevy", derive(bevy_ecs::message::Message))]
pub struct PoolWork {
    pub kind: PoolWorkKind,
    pub count: usize,
    pub time: PoolTime,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PoolTime {
    pub run: Duration,
    pub wait: Duration,
}

impl PoolTime {
    pub(crate) fn measure<R>(planned: Instant, work: impl FnOnce() -> R) -> (R, Self) {
        let started = Instant::now();
        let done = work();
        let time = Self {
            run: started.elapsed(),
            wait: started.saturating_duration_since(planned),
        };
        (done, time)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PoolWorkKind {
    Columns,
    Frames,
}

impl PoolWork {
    pub fn measure(kind: PoolWorkKind, planned: Instant, work: impl FnOnce() -> usize) -> Self {
        let (count, time) = PoolTime::measure(planned, work);
        Self { kind, count, time }
    }
}

#[derive(Clone, Default)]
pub(crate) struct Ends {
    reader: Option<Box<EndReason>>,
    writer: Option<Box<EndReason>>,
}

impl Ends {
    pub(crate) fn is_open(&self) -> bool {
        self.reader.is_none() || self.writer.is_none()
    }

    pub(crate) fn reader(&self) -> Option<EndReason> {
        self.reader.as_deref().copied()
    }

    pub(crate) fn writer(&self) -> Option<EndReason> {
        self.writer.as_deref().copied()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LinkSide {
    Reader,
    Writer,
}

pub(crate) struct EndReport {
    link: watch::Sender<LinkState>,
    side: LinkSide,
}

impl EndReport {
    pub(crate) fn new(link: watch::Sender<LinkState>, side: LinkSide) -> Self {
        Self { link, side }
    }

    pub(crate) fn send(&self, reason: EndReason) {
        self.link.send_if_modified(|link| {
            let end = match self.side {
                LinkSide::Reader => &mut link.ends.reader,
                LinkSide::Writer => &mut link.ends.writer,
            };
            let is_first = end.is_none();
            end.get_or_insert_with(|| Box::new(reason));
            is_first
        });
    }
}

impl Drop for EndReport {
    fn drop(&mut self) {
        self.send(EndReason::Internal);
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Load {
    pub(crate) packets: usize,
    pub(crate) bytes: usize,
}

impl Load {
    pub(crate) fn add(&mut self, bytes: usize) {
        self.packets = self.packets.wrapping_add(1);
        self.bytes = self.bytes.wrapping_add(bytes);
    }

    pub(crate) fn since(self, earlier: Self) -> Self {
        Self {
            packets: self.packets.wrapping_sub(earlier.packets),
            bytes: self.bytes.wrapping_sub(earlier.bytes),
        }
    }
}

#[derive(Default)]
pub(crate) struct LinkState {
    traffic: Traffic,
    pub(crate) ends: Ends,
    pub(crate) read: Load,
    pub(crate) reads_ended: bool,
    pub(crate) challenge: Option<Challenge>,
    pub(crate) answer: Option<Answer>,
    pub(crate) reader_waits: bool,
    pub(crate) reader_wait_count: u32,
}

impl LinkState {
    pub(crate) fn count_reader_wait(&mut self) {
        self.reader_waits = true;
        self.reader_wait_count = self.reader_wait_count.wrapping_add(1);
    }
}

pub struct TrafficMeter(watch::Receiver<LinkState>);

impl TrafficMeter {
    pub(crate) fn new(link: watch::Receiver<LinkState>) -> Self {
        Self(link)
    }

    #[must_use]
    pub fn read(&self) -> Traffic {
        self.0.borrow().traffic
    }

    #[must_use]
    pub fn is_final(&self) -> bool {
        self.0.has_changed().is_err()
    }
}

pub(crate) fn update(link: &watch::Sender<LinkState>, change: impl FnOnce(&mut LinkState)) {
    link.send_if_modified(|state| {
        change(state);
        false
    });
}

pub(crate) fn count(link: &watch::Sender<LinkState>, add: impl FnOnce(&mut Traffic)) {
    update(link, |state| add(&mut state.traffic));
}
