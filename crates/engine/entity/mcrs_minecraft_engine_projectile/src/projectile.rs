use bevy_ecs::component::Component;
use glam::DVec3;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_projectile::Flight;
use smallvec::SmallVec;

#[derive(Component, Clone, Debug, PartialEq)]
pub struct Projectile {
    pub(crate) flight: Flight,
    pub(crate) progress: Progress,
    pub(crate) ticks_left: u32,
    pub(crate) left_owner: bool,
    pub(crate) in_water: bool,
    pub(crate) velocity: DVec3,
    pub(crate) launcher: Option<Launcher>,
    pub(crate) struck: SmallVec<[EntityUuid; 2]>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Launcher {
    pub(crate) key: EntityUuid,
    pub(crate) player: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Progress {
    Flying,
    Stopped,
    Resumed(DVec3),
}

impl Projectile {
    pub(crate) const fn new(flight: Flight, velocity: DVec3, lifetime: u32) -> Self {
        Self {
            flight,
            progress: Progress::Flying,
            ticks_left: lifetime,
            left_owner: false,
            in_water: false,
            velocity,
            launcher: None,
            struck: SmallVec::new_const(),
        }
    }

    pub(crate) const fn launched_by(&mut self, launcher: Option<Launcher>) {
        self.launcher = launcher;
    }

    pub(crate) fn velocity_to_fly(&mut self, body: DVec3) -> Option<DVec3> {
        let written = body != self.velocity && body.is_finite();
        match self.progress {
            Progress::Stopped => {
                self.velocity = body;
                None
            }
            Progress::Flying | Progress::Resumed(_) if written => Some(body),
            Progress::Flying => Some(self.velocity),
            Progress::Resumed(velocity) => Some(velocity),
        }
    }

    #[must_use]
    pub const fn is_stopped(&self) -> bool {
        matches!(self.progress, Progress::Stopped)
    }

    pub fn resume(&mut self, velocity: DVec3) {
        if self.is_stopped() && velocity.is_finite() {
            self.progress = Progress::Resumed(velocity);
        }
    }

    pub const fn live_for(&mut self, ticks: u32) {
        self.ticks_left = ticks;
    }
}
