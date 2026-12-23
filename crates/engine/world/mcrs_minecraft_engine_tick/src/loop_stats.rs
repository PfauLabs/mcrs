use core::time::Duration;

use bevy_ecs::resource::Resource;
use mcrs_metrics::Histogram;

pub type TickTimes = Histogram<14>;

pub const NO_TICK_TIMES: TickTimes = Histogram::new([
    0.001, 0.0025, 0.005, 0.01, 0.02, 0.03, 0.04, 0.05, 0.075, 0.1, 0.25, 0.5, 1.0, 2.5,
]);

#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct LoopStats {
    pub update: TickTimes,
    pub after_update: TickTimes,
    pub between_ticks: TickTimes,
    pub skipped_ticks: u64,
}

impl Default for LoopStats {
    fn default() -> Self {
        Self {
            update: NO_TICK_TIMES,
            after_update: NO_TICK_TIMES,
            between_ticks: NO_TICK_TIMES,
            skipped_ticks: 0,
        }
    }
}

impl LoopStats {
    pub fn count_skipped(&mut self, step: Duration, tick: Duration) {
        let ticks = step.as_nanos().checked_div(tick.as_nanos()).unwrap_or(0);
        let skipped = u64::try_from(ticks.saturating_sub(1)).unwrap_or(u64::MAX);
        self.skipped_ticks = self.skipped_ticks.saturating_add(skipped);
    }
}
