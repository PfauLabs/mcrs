use crate::death_loot_table::DeathLootTable;
use crate::targets::AttackTarget;
use bevy_ecs::component::Component;
use mcrs_minecraft_protocol_field::entity::MobLooks;
use mcrs_minecraft_swing::SwingTracker;

#[derive(Component, Clone, Debug, PartialEq)]
#[require(MobSwing, AttackTarget = AttackTarget::new(None), DeathLootTable)]
pub struct Mob {
    pub looks: MobLooks,
    pub tags: Vec<String>,
}

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MobSwing(pub SwingTracker);
