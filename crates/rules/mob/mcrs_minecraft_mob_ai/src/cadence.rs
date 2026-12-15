#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Cadence {
    first: u64,
    offset: u8,
}

impl Cadence {
    #[must_use]
    pub const fn new(first_step: u64, offset: u8) -> Self {
        Self {
            first: first_step,
            offset,
        }
    }

    #[must_use]
    pub const fn is_full_evaluation(&self, tick: u64) -> bool {
        let Some(step) = tick.checked_sub(self.first) else {
            return false;
        };
        step == 0 || step % 2 != (self.offset % 2) as u64
    }

    #[must_use]
    pub const fn next_evaluation(&self, tick: u64) -> u64 {
        let tick = if tick < self.first { self.first } else { tick };
        if self.is_full_evaluation(tick) {
            tick
        } else {
            tick.saturating_add(1)
        }
    }

    #[must_use]
    pub const fn evaluation_after(&self, tick: u64) -> u64 {
        self.next_evaluation(tick.saturating_add(1))
    }

    #[must_use]
    pub const fn nth_evaluation(&self, tick: u64, n: u32) -> u64 {
        let mut evaluation = self.next_evaluation(tick);
        let mut remaining = if n == 0 { 0 } else { n - 1 };
        while remaining > 0 && evaluation <= self.first {
            evaluation = self.next_evaluation(evaluation.saturating_add(1));
            remaining -= 1;
        }
        evaluation.saturating_add(2 * remaining as u64)
    }
}
