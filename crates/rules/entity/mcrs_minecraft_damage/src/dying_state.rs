use mcrs_minecraft_entity_kind::CORPSE_REMOVAL_TICKS;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DyingState {
    pub death_time: u8,
}

impl DyingState {
    pub const fn advance(&mut self) {
        self.death_time = self.death_time.saturating_add(1);
    }

    #[must_use]
    pub const fn corpse_removed(&self) -> bool {
        self.death_time >= CORPSE_REMOVAL_TICKS
    }

    #[must_use]
    pub const fn removes_corpse_now(&self) -> bool {
        self.death_time == CORPSE_REMOVAL_TICKS
    }
}
