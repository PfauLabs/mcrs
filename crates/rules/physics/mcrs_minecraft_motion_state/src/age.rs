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

    #[must_use]
    pub const fn next(self) -> u32 {
        self.ticks.saturating_add(1)
    }

    #[must_use]
    pub fn frame_ticks_since(self, start: u32, partial_tick: f32) -> f32 {
        let ticks = i64::from(self.ticks).saturating_sub(i64::from(start));
        ticks as f32 + partial_tick
    }

    pub fn advance(&mut self) {
        self.ticks = self.next();
        self.stepped = true;
    }
}
