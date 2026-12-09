use crate::world_coordinate::WorldCoordinate;
use glam::{DVec3, Vec2};
use mcrs_minecraft_trig::{Sine, radians_from_degrees};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PlaneCoordinates {
    World([WorldCoordinate; 2]),
    Local([f64; 2]),
}

impl PlaneCoordinates {
    #[must_use]
    pub fn position(&self, origin: DVec3, yaw: f32) -> Vec2 {
        match self {
            PlaneCoordinates::World([x, z]) => {
                Vec2::new(x.resolve(origin.x) as f32, z.resolve(origin.z) as f32)
            }
            PlaneCoordinates::Local([left, forwards]) => {
                let angle = radians_from_degrees(yaw + 90.0);
                let cos = f64::from(Sine::Nearest.cos(angle));
                let sin = f64::from(Sine::Nearest.sin(angle));
                Vec2::new(
                    (origin.x + cos * forwards + sin * left) as f32,
                    (origin.z + sin * forwards - cos * left) as f32,
                )
            }
        }
    }
}
