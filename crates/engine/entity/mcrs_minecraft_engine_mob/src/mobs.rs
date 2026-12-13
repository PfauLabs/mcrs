use bevy_ecs::component::Component;
use mcrs_minecraft_entity::EntityTypeData;
use mcrs_minecraft_protocol_field::entity::MobLooks;
use mcrs_minecraft_swing::SwingTracker;

#[derive(Component, Clone, Debug, PartialEq)]
#[require(MobSwing)]
pub struct Mob {
    pub kind: &'static EntityTypeData,
    pub uuid: u128,
    pub looks: MobLooks,
    pub custom_name: Option<String>,
    pub tags: Vec<String>,
}

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MobSwing(pub SwingTracker);
