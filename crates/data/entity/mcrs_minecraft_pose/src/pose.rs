use crate::Dimensions;
use crate::Scaling;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "bevy", derive(bevy_ecs::component::Component))]
#[cfg_attr(feature = "bevy", component(immutable))]
pub enum Pose {
    #[default]
    Standing,
    FallFlying,
    Sleeping,
    Swimming,
    SpinAttack,
    Crouching,
    LongJumping,
    Dying,
    Croaking,
    UsingTongue,
    Sitting,
    Roaring,
    Sniffing,
    Emerging,
    Digging,
    Sliding,
    Shooting,
    Inhaling,
}

impl Pose {
    #[must_use]
    pub fn player_dimensions(self) -> Dimensions {
        match self {
            Pose::Crouching => Dimensions::scalable(0.6, 1.5).with_eye_height(1.27),
            Pose::Swimming | Pose::FallFlying | Pose::SpinAttack => {
                Dimensions::scalable(0.6, 0.6).with_eye_height(0.4)
            }
            Pose::Sleeping => Dimensions {
                width: 0.2,
                height: 0.2,
                eye_height: 0.2,
                scaling: Scaling::Fixed,
            },
            Pose::Dying => Dimensions {
                width: 0.2,
                height: 0.2,
                eye_height: 1.62,
                scaling: Scaling::Fixed,
            },
            Pose::Standing
            | Pose::LongJumping
            | Pose::Croaking
            | Pose::UsingTongue
            | Pose::Sitting
            | Pose::Roaring
            | Pose::Sniffing
            | Pose::Emerging
            | Pose::Digging
            | Pose::Sliding
            | Pose::Shooting
            | Pose::Inhaling => Dimensions::scalable(0.6, 1.8).with_eye_height(1.62),
        }
    }
}

#[cfg(feature = "wire")]
const POSES: [Pose; 18] = [
    Pose::Standing,
    Pose::FallFlying,
    Pose::Sleeping,
    Pose::Swimming,
    Pose::SpinAttack,
    Pose::Crouching,
    Pose::LongJumping,
    Pose::Dying,
    Pose::Croaking,
    Pose::UsingTongue,
    Pose::Sitting,
    Pose::Roaring,
    Pose::Sniffing,
    Pose::Emerging,
    Pose::Digging,
    Pose::Sliding,
    Pose::Shooting,
    Pose::Inhaling,
];

#[cfg(feature = "wire")]
impl mcrs_minecraft_wire::Encode for Pose {
    fn encode(&self, out: &mut impl mcrs_minecraft_wire::Sink) -> mcrs_minecraft_wire::Result<()> {
        mcrs_minecraft_wire::VarInt(*self as i32).encode(out)
    }
}

#[cfg(feature = "wire")]
impl mcrs_minecraft_wire::Decode<'_> for Pose {
    fn decode(r: &mut &[u8]) -> mcrs_minecraft_wire::Result<Self> {
        let id = mcrs_minecraft_wire::VarInt::decode(r)?.0;
        let pose = usize::try_from(id)
            .ok()
            .and_then(|index| POSES.get(index))
            .copied()
            .unwrap_or_default();
        Ok(pose)
    }
}
