const MIN_COLUMNS_PER_TICK: f32 = 0.01;
const MAX_COLUMNS_PER_TICK: f32 = 4096.0;
const START_COLUMNS_PER_TICK: f32 = 25.0;

const MAX_UNACKNOWLEDGED_BATCHES: u32 = 10;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct BatchPacing {
    batch_quota: f32,
    desired_columns_per_tick: f32,
    unacknowledged_batches: u32,
    max_unacknowledged_batches: u32,
    sent_batches: u32,
}

impl Default for BatchPacing {
    fn default() -> Self {
        Self {
            batch_quota: 0.0,
            desired_columns_per_tick: START_COLUMNS_PER_TICK,
            unacknowledged_batches: 0,
            max_unacknowledged_batches: 1,
            sent_batches: 0,
        }
    }
}

impl BatchPacing {
    pub(crate) fn refill(&mut self) {
        if self.unacknowledged_batches >= self.max_unacknowledged_batches {
            return;
        }
        let desired = self.desired_columns_per_tick;
        self.batch_quota = (self.batch_quota + desired).min(desired.max(1.0));
    }

    #[must_use]
    pub(crate) fn allowed(&self) -> usize {
        if self.unacknowledged_batches >= self.max_unacknowledged_batches || self.batch_quota < 1.0
        {
            return 0;
        }
        self.batch_quota as usize
    }

    #[must_use]
    pub(crate) fn is_answered(&self, batch: u32) -> bool {
        self.sent_batches.wrapping_sub(batch) > self.unacknowledged_batches
    }

    pub(crate) fn sent_batch(&mut self, columns: u32) -> u32 {
        let batch = self.sent_batches;
        self.sent_batches = batch.wrapping_add(1);
        self.unacknowledged_batches = self.unacknowledged_batches.saturating_add(1);
        self.batch_quota -= columns as f32;
        batch
    }

    pub(crate) fn acknowledge(&mut self, desired_columns_per_tick: f32) {
        self.unacknowledged_batches = self.unacknowledged_batches.saturating_sub(1);
        self.desired_columns_per_tick = if desired_columns_per_tick.is_nan() {
            MIN_COLUMNS_PER_TICK
        } else {
            desired_columns_per_tick.clamp(MIN_COLUMNS_PER_TICK, MAX_COLUMNS_PER_TICK)
        };
        if self.unacknowledged_batches == 0 {
            self.batch_quota = 1.0;
        }
        self.max_unacknowledged_batches = MAX_UNACKNOWLEDGED_BATCHES;
    }
}
