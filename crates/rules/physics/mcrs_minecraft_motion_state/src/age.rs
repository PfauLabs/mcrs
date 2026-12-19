#[cfg_attr(feature = "bevy", derive(bevy_ecs::component::Component))]
#[derive(Clone, Copy, Debug)]
pub struct Age {
    ticks: u32,
    stepped: bool,
}

impl Age {
    #[must_use]
    pub const fn new(ticks: u32) -> Self {
        Self {
            ticks,
            stepped: false,
        }
    }

    #[must_use]
    pub const fn get(self) -> u32 {
        self.ticks
    }

    #[must_use]
    pub const fn stepped(self) -> bool {
        self.stepped
    }

    pub fn advance(&mut self) {
        self.ticks = self.ticks.saturating_add(1);
        self.stepped = true;
    }
}
