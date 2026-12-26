use std::time::Duration;

use tokio::sync::watch;

use crate::keep_alive::{Answer, Challenge};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Traffic {
    pub received_bytes: u64,
    pub received_frames: u64,
    pub sent_bytes: u64,
    pub sent_frames: u64,
    pub framing: Duration,
}

impl Traffic {
    pub fn add(&mut self, other: Self) {
        self.received_bytes = self.received_bytes.saturating_add(other.received_bytes);
        self.received_frames = self.received_frames.saturating_add(other.received_frames);
        self.sent_bytes = self.sent_bytes.saturating_add(other.sent_bytes);
        self.sent_frames = self.sent_frames.saturating_add(other.sent_frames);
        self.framing = self.framing.saturating_add(other.framing);
    }
}

#[derive(Default)]
pub(crate) struct LinkState {
    traffic: Traffic,
    pub(crate) challenge: Option<Challenge>,
    pub(crate) answer: Option<Answer>,
    pub(crate) reader_waits: bool,
    pub(crate) reader_wait_count: u32,
}

impl LinkState {
    pub(crate) fn channel() -> (watch::Sender<Self>, watch::Receiver<Self>) {
        watch::channel(Self::default())
    }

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
