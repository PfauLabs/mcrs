#[cfg(feature = "bevy")]
use bevy_ecs::query::{AnyOf, Changed, Or};
use glam::DVec3;

use crate::interpolation::{Interpolation, Start};
use crate::path::PacketPath;
use mcrs_minecraft_core::Look;
use mcrs_minecraft_motion_state::Transform;

#[cfg_attr(
    feature = "bevy",
    derive(bevy_ecs::component::Component),
    require(mcrs_minecraft_motion_state::OnGround)
)]
#[derive(Clone, Debug, PartialEq)]
pub struct Motion {
    pub previous: Transform,
    pub delta_base: DVec3,
    pub interpolation: Interpolation,
}

impl Motion {
    #[must_use]
    pub fn new(transform: Transform, delta_base: DVec3) -> Self {
        Self {
            previous: transform,
            delta_base,
            interpolation: Interpolation::default(),
        }
    }

    #[must_use]
    pub fn start(
        &mut self,
        current: Transform,
        path: Option<PacketPath>,
        rotation: Option<Look>,
        length: u32,
    ) -> Transform {
        let start = self.interpolation.start(current, path, rotation, length);
        self.landed(current, start)
    }

    #[must_use]
    pub fn replace_target(
        &mut self,
        current: Transform,
        path: Option<PacketPath>,
        rotation: Option<Look>,
        length: u32,
    ) -> Transform {
        let start = self
            .interpolation
            .replace_target(current, path, rotation, length);
        self.landed(current, start)
    }

    fn landed(&mut self, current: Transform, start: Start) -> Transform {
        match start {
            Start::Snap(landed) => {
                self.previous = landed;
                landed
            }
            Start::Unchanged | Start::Extended => current,
        }
    }

    #[must_use]
    pub fn movement(&self, current: &Transform) -> DVec3 {
        current.translation - self.previous.translation
    }

    #[must_use]
    pub fn frame_position(&self, current: &Transform, partial_tick: f32) -> DVec3 {
        self.previous
            .translation
            .lerp(current.translation, f64::from(partial_tick))
    }
}

#[cfg_attr(feature = "bevy", derive(bevy_ecs::component::Component))]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DrawnAt(pub Transform);

#[cfg(feature = "bevy")]
pub type DrawnAtQuery = AnyOf<(&'static Transform, &'static DrawnAt)>;

pub type DrawnAtRow<'a> = (Option<&'a Transform>, Option<&'a DrawnAt>);

#[cfg(feature = "bevy")]
pub type DrawnAtChanged = Or<(Changed<Transform>, Changed<DrawnAt>)>;

impl From<DrawnAtRow<'_>> for DrawnAt {
    fn from((transform, drawn_at): DrawnAtRow<'_>) -> Self {
        transform
            .map(|&transform| Self(transform))
            .or(drawn_at.copied())
            .unwrap_or_default()
    }
}
