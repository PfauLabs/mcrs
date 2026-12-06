use crate::world_coordinate::WorldCoordinate;
use glam::{BVec3, DVec3, Vec3};
use mcrs_minecraft_core::Look;
use mcrs_minecraft_trig::{Sine, radians_from_degrees};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Coordinates {
    World([WorldCoordinate; 3]),
    Local([f64; 3]),
}

pub(crate) fn local_position(
    anchor: DVec3,
    yaw: f32,
    pitch: f32,
    [left, up, forwards]: [f64; 3],
) -> DVec3 {
    let (cos_yaw, sin_yaw) = (
        Sine::Nearest.cos(radians_from_degrees(yaw + 90.0)),
        Sine::Nearest.sin(radians_from_degrees(yaw + 90.0)),
    );
    let (cos_pitch, sin_pitch) = (
        Sine::Nearest.cos(radians_from_degrees(-pitch)),
        Sine::Nearest.sin(radians_from_degrees(-pitch)),
    );
    let (cos_up_pitch, sin_up_pitch) = (
        Sine::Nearest.cos(radians_from_degrees(-pitch + 90.0)),
        Sine::Nearest.sin(radians_from_degrees(-pitch + 90.0)),
    );
    let forward = Vec3::new(cos_yaw * cos_pitch, sin_pitch, sin_yaw * cos_pitch).as_dvec3();
    let upward = Vec3::new(cos_yaw * cos_up_pitch, sin_up_pitch, sin_yaw * cos_up_pitch).as_dvec3();
    let leftward = -forward.cross(upward);
    anchor + forward * forwards + upward * up + leftward * left
}

impl Coordinates {
    #[must_use]
    pub fn position(&self, origin: DVec3, anchor: DVec3, look: Look) -> DVec3 {
        match self {
            Coordinates::World([x, y, z]) => DVec3::new(
                x.resolve(origin.x),
                y.resolve(origin.y),
                z.resolve(origin.z),
            ),
            Coordinates::Local(local) => local_position(anchor, look.yaw, look.pitch, *local),
        }
    }

    #[must_use]
    pub fn relative(&self) -> BVec3 {
        match self {
            Coordinates::World(axes) => BVec3::from(axes.map(|axis| axis.relative)),
            Coordinates::Local(_) => BVec3::TRUE,
        }
    }
}
