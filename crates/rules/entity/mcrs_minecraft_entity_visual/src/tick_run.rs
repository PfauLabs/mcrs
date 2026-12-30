#[cfg_attr(feature = "bevy", derive(bevy_ecs::component::Component))]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TickRun {
    #[default]
    Ticks,
    Stopped,
}

impl TickRun {
    #[must_use]
    pub fn partial_tick<T: From<f32>>(self, residual: T) -> T {
        match self {
            Self::Ticks => residual,
            Self::Stopped => T::from(1.0),
        }
    }
}
