use bevy_ecs::resource::Resource;
use bevy_ecs::system::Res;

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

#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct TickState {
    pub(crate) rate: f32,
    pub(crate) frozen: bool,
    pub(crate) sprint: Option<SprintEnd>,
    pub(crate) steps: u64,
    pub(crate) runs_normally: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SprintEnd {
    pub(crate) frozen: bool,
}

impl TickState {
    pub(crate) fn new(rate: f32) -> Self {
        Self {
            rate,
            frozen: false,
            sprint: None,
            steps: 0,
            runs_normally: true,
        }
    }

    pub fn edit(&mut self, edit: PaceEdit) {
        match edit {
            PaceEdit::StartSprint { .. } => {
                self.sprint = Some(SprintEnd {
                    frozen: self.frozen,
                });
                self.frozen = false;
            }
            PaceEdit::StopSprint => self.stop_sprint(),
            PaceEdit::TickRate { rate } => self.rate = rate,
            PaceEdit::Freeze => {
                self.stop_sprint();
                self.steps = 0;
                self.frozen = true;
            }
            PaceEdit::Unfreeze => {
                self.frozen = false;
                if let Some(end) = &mut self.sprint {
                    end.frozen = false;
                }
            }
            PaceEdit::Step { ticks } => self.steps = ticks,
            PaceEdit::StopStep => self.steps = 0,
        }
    }

    fn stop_sprint(&mut self) {
        if let Some(end) = self.sprint.take() {
            self.frozen = end.frozen;
        }
    }

    #[must_use]
    pub fn rate(self) -> f32 {
        self.rate
    }

    #[must_use]
    pub fn target_nanos(self) -> u64 {
        (1.0e9 / f64::from(self.rate)) as u64
    }

    #[must_use]
    pub fn is_frozen(self) -> bool {
        self.frozen
    }

    #[must_use]
    pub fn is_sprinting(self) -> bool {
        self.sprint.is_some()
    }

    #[must_use]
    pub fn steps(self) -> u64 {
        self.steps
    }

    #[must_use]
    pub fn runs_normally(self) -> bool {
        self.runs_normally
    }
}

#[must_use]
pub fn tick_runs_normally(state: Option<Res<TickState>>) -> bool {
    state.is_none_or(|state| state.runs_normally)
}
