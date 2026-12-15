use bevy_ecs::resource::Resource;
use std::marker::PhantomData;
use std::mem;

const LOG_PERIOD: u64 = 200;

#[derive(Resource, Debug)]
pub(crate) struct AiWindow<B: 'static> {
    brain: PhantomData<fn() -> B>,
    ticks: u64,
    mobs: u64,
    evaluations: u64,
}

impl<B> Default for AiWindow<B> {
    fn default() -> Self {
        Self {
            brain: PhantomData,
            ticks: 0,
            mobs: 0,
            evaluations: 0,
        }
    }
}

impl<B> AiWindow<B> {
    pub(crate) fn record(&mut self, tick: u64, mobs: u64, evaluations: u64) {
        self.mobs = mobs;
        self.ticks += 1;
        self.evaluations += evaluations;
        if !tick.is_multiple_of(LOG_PERIOD) {
            return;
        }
        let window = mem::take(self);
        if window.mobs > 0 && window.ticks > 0 {
            tracing::debug!(
                target: "mcrs_ai",
                tick,
                mobs = window.mobs,
                evaluations_per_tick = window.evaluations / window.ticks,
                "mob AI"
            );
        }
    }
}
