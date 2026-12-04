use glam::Vec3;

use crate::channel::Channel;
use crate::clip::ClipBone;
use crate::pose::PoseBone;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ChannelKind {
    Rotation,
    Position,
    Scale,
}

impl ChannelKind {
    pub fn of(clip_bone: &ClipBone) -> [(Self, Option<&Channel>); 3] {
        [
            (Self::Rotation, clip_bone.rotation.as_ref()),
            (Self::Position, clip_bone.position.as_ref()),
            (Self::Scale, clip_bone.scale.as_ref()),
        ]
    }

    pub fn current(self, bone: &PoseBone, rest: Vec3, axis: usize) -> f32 {
        let value = match self {
            Self::Rotation => rest + bone.rotation,
            Self::Position => bone.position,
            Self::Scale => bone.scale,
        };
        value.to_array().get(axis).copied().unwrap_or(0.0)
    }

    pub fn apply(self, bone: &mut PoseBone, sample: [f32; 3], weight: f32) {
        let target = match self {
            Self::Rotation => &mut bone.rotation,
            Self::Position => &mut bone.position,
            Self::Scale => &mut bone.scale,
        };
        let mut values = target.to_array();
        for (current, value) in values.iter_mut().zip(sample) {
            if !value.is_finite() {
                continue;
            }
            *current = match self {
                Self::Scale => *current * (1.0 + (value - 1.0) * weight),
                Self::Rotation | Self::Position => *current + weight * value,
            };
        }
        *target = Vec3::from_array(values);
    }
}
