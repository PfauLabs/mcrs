use bevy_ecs::resource::Resource;

use crate::tick_state::TickState;
use crate::tick_timing::TickTiming;

pub const TICK_SAMPLES: usize = 100;

#[derive(Resource, Clone, Debug, PartialEq)]
pub struct TickPace {
    state: TickState,
    samples: [u64; TICK_SAMPLES],
    ticks: u64,
    sprint: Option<Sprint>,
    sprint_tick: bool,
    report: Option<SprintReport>,
    state_changed: bool,
    announced_steps: Option<u64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Sprint {
    remaining: u64,
    ran: u64,
    nanos: u64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PaceEdit {
    StartSprint { ticks: u64 },
    StopSprint,
    TickRate { rate: f32 },
    Freeze,
    Unfreeze,
    Step { ticks: u64 },
    StopStep,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SprintReport {
    pub ticks: u64,
    pub nanos: u64,
}

impl SprintReport {
    #[must_use]
    pub fn ticks_per_second(self) -> i32 {
        let millis = self.millis();
        i32::try_from((1000.0 * self.ticks as f64 / millis) as i64).unwrap_or(i32::MAX)
    }

    #[must_use]
    pub fn millis_per_tick(self, target_millis: f64) -> f64 {
        if self.ticks == 0 {
            target_millis
        } else {
            self.millis() / self.ticks as f64
        }
    }

    fn millis(self) -> f64 {
        self.nanos.max(1) as f64 / 1.0e6
    }
}

impl TickPace {
    #[must_use]
    pub fn new(tick_rate: u32) -> Self {
        Self {
            state: TickState::new(tick_rate.max(1) as f32),
            samples: [0; TICK_SAMPLES],
            ticks: 0,
            sprint: None,
            sprint_tick: false,
            report: None,
            state_changed: false,
            announced_steps: None,
        }
    }

    #[must_use]
    pub fn state(&self) -> TickState {
        self.state
    }

    #[must_use]
    pub fn timing(&self) -> TickTiming {
        let mut sorted = self.samples;
        sorted.sort_unstable();
        let at = |index: usize| sorted.get(index).copied().unwrap_or_default();
        TickTiming {
            average_nanos: self.average_nanos(),
            median_nanos: at(50),
            p95_nanos: at(95),
            p99_nanos: at(99),
        }
    }

    fn average_nanos(&self) -> u64 {
        let written = self.ticks.clamp(1, TICK_SAMPLES as u64);
        let sum = self
            .samples
            .iter()
            .fold(0u64, |sum, &sample| sum.saturating_add(sample));
        sum / written
    }

    pub fn edit(&mut self, edit: PaceEdit) {
        let before = self.state;
        self.state.edit(edit);
        if let PaceEdit::StartSprint { ticks } = edit {
            self.sprint = Some(Sprint {
                remaining: ticks,
                ran: 0,
                nanos: 0,
            });
        } else if let Some(sprint) = self.sprint.take_if(|_| !self.state.is_sprinting()) {
            self.report = Some(SprintReport {
                ticks: sprint.ran,
                nanos: sprint.nanos,
            });
        }
        self.state_changed |= match edit {
            PaceEdit::Step { .. } | PaceEdit::StopStep => false,
            PaceEdit::StopSprint => before.is_sprinting(),
            PaceEdit::StartSprint { .. }
            | PaceEdit::TickRate { .. }
            | PaceEdit::Freeze
            | PaceEdit::Unfreeze => true,
        };
        if self.state.steps != before.steps || matches!(edit, PaceEdit::Step { .. }) {
            self.announced_steps = Some(self.state.steps);
        }
    }

    #[must_use]
    pub fn has_report(&self) -> bool {
        self.report.is_some()
    }

    pub fn take_report(&mut self) -> Option<SprintReport> {
        self.report.take()
    }

    pub fn take_state_change(&mut self) -> bool {
        core::mem::take(&mut self.state_changed)
    }

    pub fn take_steps_change(&mut self) -> Option<u64> {
        self.announced_steps.take()
    }

    pub fn begin_tick(&mut self) {
        self.sprint_tick = false;
        match &mut self.sprint {
            Some(sprint) if sprint.remaining == 0 => {
                self.edit(PaceEdit::StopSprint);
            }
            Some(sprint) => {
                sprint.remaining = sprint.remaining.saturating_sub(1);
                self.sprint_tick = true;
            }
            None => {}
        }
        self.state.runs_normally = !self.state.frozen || self.state.steps > 0;
        self.state.steps = self.state.steps.saturating_sub(1);
    }

    pub fn end_tick(&mut self, nanos: u64) -> bool {
        let slot = (self.ticks % TICK_SAMPLES as u64) as usize;
        if let Some(sample) = self.samples.get_mut(slot) {
            *sample = nanos;
        }
        self.ticks = self.ticks.saturating_add(1);
        if let Some(sprint) = self.sprint.as_mut().filter(|_| self.sprint_tick) {
            sprint.ran = sprint.ran.saturating_add(1);
            sprint.nanos = sprint.nanos.saturating_add(nanos);
        }
        self.sprint.is_some()
    }
}

#[cfg(test)]
mod tests {
    use alloc::vec::Vec;

    use super::*;

    #[test]
    fn a_sprint_of_n_ticks_runs_n_ticks_and_ends_at_the_start_of_the_next() {
        let mut pace = TickPace::new(20);
        pace.edit(PaceEdit::StartSprint { ticks: 3 });
        let mut waits = Vec::new();
        for _ in 0..5 {
            pace.begin_tick();
            waits.push(!pace.end_tick(10_000_000));
        }
        assert_eq!(waits, [false, false, false, true, true]);
        assert_eq!(
            pace.take_report(),
            Some(SprintReport {
                ticks: 3,
                nanos: 30_000_000
            })
        );
        assert_eq!(pace.take_report(), None);
    }

    #[test]
    fn the_report_divides_by_the_ticks_and_the_average_by_the_written_samples() {
        let report = SprintReport {
            ticks: 200,
            nanos: 1_000_000_000,
        };
        assert_eq!(report.ticks_per_second(), 200);
        assert_eq!(report.millis_per_tick(50.0), 5.0);
        let idle = SprintReport { ticks: 0, nanos: 0 };
        assert_eq!(idle.millis_per_tick(50.0), 50.0);

        let mut pace = TickPace::new(20);
        pace.end_tick(4);
        pace.end_tick(8);
        assert_eq!(pace.timing().average_nanos, 6, "two ticks wrote a sample");
    }

    #[test]
    fn a_sprint_restores_the_frozen_state_unless_unfreeze_ran_during_it() {
        for (unfreeze, frozen_after) in [(false, true), (true, false)] {
            let mut pace = TickPace::new(20);
            pace.edit(PaceEdit::Freeze);
            pace.edit(PaceEdit::StartSprint { ticks: 1 });
            assert!(!pace.state().is_frozen(), "a sprint unfreezes the game");
            if unfreeze {
                pace.edit(PaceEdit::Unfreeze);
            }
            pace.begin_tick();
            pace.begin_tick();
            assert_eq!(
                pace.state().is_frozen(),
                frozen_after,
                "unfreeze {unfreeze}"
            );
        }
    }
}
