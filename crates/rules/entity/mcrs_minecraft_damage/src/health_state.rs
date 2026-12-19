#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HealthState {
    pub health: f32,
    pub absorption: f32,
}

impl HealthState {
    #[must_use]
    pub const fn new(health: f32) -> Self {
        Self {
            health,
            absorption: 0.0,
        }
    }

    #[must_use]
    pub const fn has_health(&self) -> bool {
        self.health > 0.0
    }
}
