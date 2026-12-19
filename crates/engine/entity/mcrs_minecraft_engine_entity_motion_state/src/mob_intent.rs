use bevy_ecs::component::Component;

#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub struct MobIntent {
    pub yaw: Option<f32>,
    pub pitch: Option<f32>,
    pub head_yaw: Option<f32>,
    pub body_yaw: Option<f32>,
}
