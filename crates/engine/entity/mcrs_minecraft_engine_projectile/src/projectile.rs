use bevy_ecs::component::Component;
use glam::DVec3;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_projectile::{Flight, Medium};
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
pub(crate) struct Landing {
    pub(crate) position: DVec3,
    pub(crate) velocity: DVec3,
    pub(crate) progress: Progress,
    pub(crate) in_water: bool,
    pub(crate) left_owner: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Progress {
    Flying,
    Stopped(Medium),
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

    pub(crate) const fn land(&mut self, landing: Landing) {
        self.progress = landing.progress;
        self.velocity = landing.velocity;
        self.in_water = landing.in_water;
        self.left_owner = landing.left_owner;
    }

    pub(crate) const fn launched_by(&mut self, launcher: Option<Launcher>) {
        self.launcher = launcher;
    }

    pub(crate) const fn medium(&self) -> Medium {
        if self.in_water {
            Medium::Water
        } else {
            Medium::Air
        }
    }

    pub(crate) fn velocity_to_fly(&self, body: DVec3) -> Option<DVec3> {
        let written = body != self.velocity && body.is_finite();
        let velocity = match self.progress {
            Progress::Stopped(_) => return None,
            Progress::Flying | Progress::Resumed(_) if written => body,
            Progress::Flying => self.velocity,
            Progress::Resumed(velocity) => velocity,
        };
        Some(velocity.clamp_length_max(Flight::MAX_SPEED))
    }

    pub(crate) fn velocity_to_show(&self, body: DVec3) -> DVec3 {
        if self.is_stopped() || !body.is_finite() {
            self.velocity
        } else {
            body.clamp_length_max(Flight::MAX_SPEED)
        }
    }

    #[must_use]
    pub const fn is_stopped(&self) -> bool {
        matches!(self.progress, Progress::Stopped(_))
    }

    pub fn resume(&mut self, velocity: DVec3) {
        if self.is_stopped() && velocity.is_finite() {
            self.progress = Progress::Resumed(velocity);
        }
    }

    pub fn deflect(&mut self, velocity: DVec3) {
        if let Progress::Stopped(medium) = self.progress {
            self.resume(self.flight.after_hit(velocity, medium));
        }
    }

    pub const fn live_for(&mut self, ticks: u32) {
        self.ticks_left = ticks;
    }
}
