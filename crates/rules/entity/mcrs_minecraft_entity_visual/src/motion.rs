use glam::DVec3;

use crate::interpolation::{Interpolation, LinearInterpolation, Start};
use crate::path::PacketPath;
use crate::placement::{Placement, Rotation};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InterpolationForm {
    Path(u32),
    Linear(u32),
    None,
}

#[cfg_attr(feature = "bevy", derive(bevy_ecs::component::Component))]
#[derive(Clone, Debug, PartialEq)]
pub struct Motion {
    pub current: Placement,
    pub previous: Placement,
    pub delta_base: DVec3,
    pub on_ground: bool,
    pub in_water: bool,
    pub interpolation: Interpolation,
    pub linear: LinearInterpolation,
}

impl Motion {
    #[must_use]
    pub fn new(placement: Placement, delta_base: DVec3) -> Self {
        Self {
            current: placement,
            previous: placement,
            delta_base,
            on_ground: false,
            in_water: false,
            interpolation: Interpolation::default(),
            linear: LinearInterpolation::default(),
        }
    }

    pub fn snap(&mut self, placement: Placement) {
        self.current = placement;
        self.previous = placement;
    }

    #[must_use]
    pub fn reference(&self, current: Placement) -> Placement {
        self.linear.reference(self.interpolation.reference(current))
    }

    pub fn start(
        &mut self,
        current: Placement,
        path: Option<PacketPath>,
        rotation: Option<Rotation>,
        form: InterpolationForm,
    ) {
        let position = path.as_ref().and_then(PacketPath::end);
        let end = self.reference(current).moved_to(position, rotation);
        match form {
            InterpolationForm::Path(length) => {
                if let Start::Snap(placement) =
                    self.interpolation.start(current, path, rotation, length)
                {
                    self.snap(placement);
                }
            }
            InterpolationForm::Linear(0) => self.snap(end),
            InterpolationForm::Linear(length) => self.linear.start(current, end, length),
            InterpolationForm::None => self.current = end,
        }
    }

    #[must_use]
    pub fn movement(&self) -> DVec3 {
        self.current.position - self.previous.position
    }

    #[must_use]
    pub fn frame_position(&self, partial_tick: f32) -> DVec3 {
        self.previous
            .position
            .lerp(self.current.position, f64::from(partial_tick))
    }
}
