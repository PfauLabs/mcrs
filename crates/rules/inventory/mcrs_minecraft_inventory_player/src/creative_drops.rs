const DROP_COST: u16 = 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CreativeDropLimit {
    Client,
    Server,
}

impl CreativeDropLimit {
    #[must_use]
    pub fn counter(self) -> u16 {
        match self {
            Self::Client => 1280,
            Self::Server => 1480,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "bevy", derive(bevy_ecs::component::Component))]
pub struct CreativeDrops {
    counter: u16,
    at: u64,
}

impl CreativeDrops {
    #[must_use]
    pub fn allows(self, now: u64, limit: CreativeDropLimit) -> bool {
        self.counter_at(now) < limit.counter()
    }

    pub fn charge(&mut self, now: u64, drops: usize) {
        let drops = u16::try_from(drops).unwrap_or(u16::MAX);
        self.counter = self
            .counter_at(now)
            .saturating_add(DROP_COST.saturating_mul(drops));
        self.at = now;
    }

    pub fn try_drop(&mut self, now: u64, limit: CreativeDropLimit) -> bool {
        let allowed = self.allows(now, limit);
        if allowed {
            self.charge(now, 1);
        }
        allowed
    }

    fn counter_at(self, now: u64) -> u16 {
        let elapsed = u16::try_from(now.saturating_sub(self.at)).unwrap_or(u16::MAX);
        self.counter.saturating_sub(elapsed)
    }
}
