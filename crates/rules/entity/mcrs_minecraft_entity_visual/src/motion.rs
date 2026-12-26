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

#[derive(Clone, Debug, PartialEq)]
pub enum MotionInterpolation {
    Path(Interpolation),
    Linear(LinearInterpolation),
}

impl Default for MotionInterpolation {
    fn default() -> Self {
        Self::Path(Interpolation::default())
    }
}

impl MotionInterpolation {
    #[must_use]
    pub fn is_active(&self) -> bool {
        match self {
            Self::Path(path) => path.is_active(),
            Self::Linear(linear) => linear.is_active(),
        }
    }

    fn reference(&self, current: Placement) -> Placement {
        match self {
            Self::Path(path) => path.reference(current),
            Self::Linear(linear) => linear.reference(current),
        }
    }

    #[must_use]
    pub(crate) fn step(&mut self, current: Placement, tick_speed: f32) -> Placement {
        match self {
            Self::Path(path) => path.step(current, tick_speed),
            Self::Linear(linear) => linear.step(current),
        }
    }
}

#[cfg_attr(feature = "bevy", derive(bevy_ecs::component::Component))]
#[derive(Clone, Debug, PartialEq)]
pub struct Motion {
    pub current: Placement,
    pub previous: Placement,
    pub delta_base: DVec3,
    pub on_ground: bool,
    pub in_water: bool,
    pub interpolation: MotionInterpolation,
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
            interpolation: MotionInterpolation::default(),
        }
    }

    pub fn snap(&mut self, placement: Placement) {
        self.current = placement;
        self.previous = placement;
    }

    #[must_use]
    pub fn reference(&self, current: Placement) -> Placement {
        self.interpolation.reference(current)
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
                let mut along = match std::mem::take(&mut self.interpolation) {
                    MotionInterpolation::Path(along) => along,
                    MotionInterpolation::Linear(_) => Interpolation::default(),
                };
                let outcome = along.start(current, path, rotation, length);
                self.interpolation = MotionInterpolation::Path(along);
                if let Start::Snap(placement) = outcome {
                    self.snap(placement);
                }
            }
            InterpolationForm::Linear(0) => {
                self.interpolation = MotionInterpolation::Linear(LinearInterpolation::default());
                self.snap(end);
            }
            InterpolationForm::Linear(length) => {
                let mut linear = match std::mem::take(&mut self.interpolation) {
                    MotionInterpolation::Linear(linear) => linear,
                    MotionInterpolation::Path(_) => LinearInterpolation::default(),
                };
                linear.start(current, end, length);
                self.interpolation = MotionInterpolation::Linear(linear);
            }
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
