use bevy_ecs::resource::Resource;
use std::marker::PhantomData;
use std::mem;

const LOG_PERIOD: u64 = 200;

#[derive(Resource, Debug)]
pub(crate) struct AiWindow<A: 'static> {
    ai: PhantomData<fn() -> A>,
    ticks: u64,
    mobs: u64,
    evaluations: u64,
}

impl<A> Default for AiWindow<A> {
    fn default() -> Self {
        Self {
            ai: PhantomData,
            ticks: 0,
            mobs: 0,
            evaluations: 0,
        }
    }
}

impl<A> AiWindow<A> {
    pub(crate) fn record(&mut self, tick: u64, mobs: u64, evaluations: u64) {
        self.mobs = mobs;
        add_count(&mut self.ticks, 1, "ticks of the log window");
        add_count(
            &mut self.evaluations,
            evaluations,
            "evaluations of the log window",
        );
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

pub(crate) fn add_count(counter: &mut u64, amount: u64, name: &'static str) {
    if let Some(total) = counter.checked_add(amount) {
        *counter = total;
    } else {
        tracing::error!(counter = name, "a mob AI count is at the maximum");
    }
}
