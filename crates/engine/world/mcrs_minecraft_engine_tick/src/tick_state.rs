use bevy_ecs::resource::Resource;
use bevy_ecs::system::Res;

#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct TickState {
    pub(crate) rate: f32,
    pub(crate) frozen: bool,
    pub(crate) sprinting: bool,
    pub(crate) steps: u64,
    pub(crate) runs_normally: bool,
}

impl TickState {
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
        self.sprinting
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
