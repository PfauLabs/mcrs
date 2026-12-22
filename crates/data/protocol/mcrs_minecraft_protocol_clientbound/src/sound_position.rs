use glam::{DVec3, IVec3};
use mcrs_minecraft_protocol::{Decode, Encode};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Encode, Decode)]
pub struct SoundPosition(IVec3);

impl From<DVec3> for SoundPosition {
    fn from(position: DVec3) -> Self {
        Self((position * 8.0).as_ivec3())
    }
}

impl From<SoundPosition> for DVec3 {
    fn from(position: SoundPosition) -> Self {
        (position.0.as_vec3() / 8.0).as_dvec3()
    }
}
