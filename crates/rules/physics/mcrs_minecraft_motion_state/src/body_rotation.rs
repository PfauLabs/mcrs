#[cfg_attr(feature = "bevy", derive(bevy_ecs::component::Component))]
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct BodyRotation {
    pub head_yaw: f32,
    pub body_yaw: f32,
}
