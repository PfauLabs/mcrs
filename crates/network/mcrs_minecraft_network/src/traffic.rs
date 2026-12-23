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
