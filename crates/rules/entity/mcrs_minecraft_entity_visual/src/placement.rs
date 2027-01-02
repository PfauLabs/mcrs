use glam::DVec3;
use mcrs_minecraft_core::Look;
use mcrs_minecraft_motion_state::Transform;
use mcrs_minecraft_numeric as numeric;
use mcrs_minecraft_trig as trig;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Placement {
    pub position: DVec3,
    pub look: Look,
}

impl Placement {
    #[must_use]
    pub(crate) const fn new(position: DVec3, yaw: f32, pitch: f32) -> Self {
        Self {
            position,
            look: Look { yaw, pitch },
        }
    }

    #[must_use]
    pub(crate) fn towards(&self, to: &Placement, t: f32) -> Placement {
        Placement {
            position: self.position.lerp(to.position, f64::from(t)),
            look: Look {
                yaw: trig::alerp(t, self.look.yaw, to.look.yaw),
                pitch: numeric::lerp(t, self.look.pitch, to.look.pitch),
            },
        }
    }
}

impl From<Transform> for Placement {
    fn from(transform: Transform) -> Self {
        Self {
            position: transform.translation,
            look: transform.rotation.into(),
        }
    }
}
