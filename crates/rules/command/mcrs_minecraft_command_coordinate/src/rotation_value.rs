use crate::world_coordinate::WorldCoordinate;
use mcrs_minecraft_core::Look;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RotationValue {
    pub yaw: WorldCoordinate,
    pub pitch: WorldCoordinate,
}

impl RotationValue {
    #[must_use]
    pub fn resolve(&self, origin: Look) -> Look {
        Look {
            yaw: self.yaw.resolve(f64::from(origin.yaw)) as f32,
            pitch: self.pitch.resolve(f64::from(origin.pitch)) as f32,
        }
    }
}
