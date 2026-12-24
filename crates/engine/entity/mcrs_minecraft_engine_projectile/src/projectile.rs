use bevy_ecs::component::Component;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_projectile::Flight;

#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct Projectile {
    pub(crate) flight: Flight,
    pub(crate) progress: Progress,
    pub(crate) ticks_left: u32,
    pub(crate) left_owner: bool,
    pub(crate) in_water: bool,
    pub(crate) last_struck: Option<EntityUuid>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Progress {
    Flying,
    Stopped,
    Resumed,
}

impl Projectile {
    pub(crate) const fn new(flight: Flight, lifetime: u32) -> Self {
        Self {
            flight,
            progress: Progress::Flying,
            ticks_left: lifetime,
            left_owner: false,
            in_water: false,
            last_struck: None,
        }
    }

    #[must_use]
    pub const fn is_stopped(&self) -> bool {
        matches!(self.progress, Progress::Stopped)
    }

    pub const fn resume(&mut self) {
        if self.is_stopped() {
            self.progress = Progress::Resumed;
        }
    }

    pub const fn live_for(&mut self, ticks: u32) {
        self.ticks_left = ticks;
    }
}
