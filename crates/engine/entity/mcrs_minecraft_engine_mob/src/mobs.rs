use bevy_ecs::component::Component;
use mcrs_minecraft_protocol_field::entity::MobLooks;
use mcrs_minecraft_swing::SwingTracker;

#[derive(Component, Clone, Debug, Default, PartialEq)]
#[require(MobSwing)]
pub struct Mob {
    pub looks: MobLooks,
    pub tags: Vec<String>,
}

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MobSwing(pub SwingTracker);
