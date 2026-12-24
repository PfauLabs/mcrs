use std::time::Duration;

use tokio::sync::watch;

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

pub struct TrafficMeter(watch::Receiver<Traffic>);

impl TrafficMeter {
    pub(crate) fn new(traffic: watch::Receiver<Traffic>) -> Self {
        Self(traffic)
    }

    #[must_use]
    pub fn read(&self) -> Traffic {
        *self.0.borrow()
    }

    #[must_use]
    pub fn is_final(&self) -> bool {
        self.0.has_changed().is_err()
    }
}

pub(crate) fn count(traffic: &watch::Sender<Traffic>, add: impl FnOnce(&mut Traffic)) {
    traffic.send_if_modified(|traffic| {
        add(traffic);
        false
    });
}
