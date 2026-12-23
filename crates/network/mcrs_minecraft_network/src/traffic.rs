use std::time::Duration;

use tokio::sync::watch;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Traffic {
    pub received_bytes: u64,
    pub sent_bytes: u64,
    pub framing: Duration,
}

pub(crate) fn count(traffic: &watch::Sender<Traffic>, add: impl FnOnce(&mut Traffic)) {
    traffic.send_if_modified(|traffic| {
        add(traffic);
        false
    });
}
