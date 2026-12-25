use glam::DVec3;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Flight {
    pub family: ProjectileFamily,
    pub gravity: f64,
    pub air_drag: f32,
    pub water_drag: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProjectileFamily {
    Arrow,
    Thrown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Medium {
    Air,
    Water,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FlightStep {
    pub displacement: DVec3,
    pub at_hit: DVec3,
    pub after: DVec3,
}

impl Flight {
    pub const ARROW: Self = Self {
        family: ProjectileFamily::Arrow,
        gravity: 0.05,
        air_drag: 0.99,
        water_drag: 0.6,
    };

    pub const THROWN: Self = Self {
        family: ProjectileFamily::Thrown,
        gravity: 0.03,
        air_drag: 0.99,
        water_drag: 0.8,
    };

    pub const MAX_SPEED: f64 = 100.0;

    #[must_use]
    pub fn after_hit(&self, velocity: DVec3, medium: Medium) -> DVec3 {
        let fall = DVec3::Y * self.gravity;
        match (self.family, medium) {
            (ProjectileFamily::Arrow, Medium::Air) => velocity * f64::from(self.air_drag) - fall,
            (ProjectileFamily::Arrow, Medium::Water) => velocity - fall,
            (ProjectileFamily::Thrown, _) => velocity,
        }
    }

    #[must_use]
    pub fn step(&self, velocity: DVec3, medium: Medium) -> FlightStep {
        let velocity = velocity.clamp_length_max(Self::MAX_SPEED);
        let fall = DVec3::Y * self.gravity;
        let drag = f64::from(match medium {
            Medium::Air => self.air_drag,
            Medium::Water => self.water_drag,
        });
        match self.family {
            ProjectileFamily::Arrow => {
                let slowed = (velocity * drag).clamp_length_max(Self::MAX_SPEED);
                FlightStep {
                    displacement: velocity,
                    at_hit: match medium {
                        Medium::Air => velocity,
                        Medium::Water => slowed,
                    },
                    after: (slowed - fall).clamp_length_max(Self::MAX_SPEED),
                }
            }
            ProjectileFamily::Thrown => {
                let velocity = ((velocity - fall) * drag).clamp_length_max(Self::MAX_SPEED);
                FlightStep {
                    displacement: velocity,
                    at_hit: velocity,
                    after: velocity,
                }
            }
        }
    }
}
